use std::collections::HashSet;
use std::ops::Range;

use files_convert::{Codec, Compression, Quality};
use files_core::{Location, SortKey, ViewMode};
use files_vfs::{Conflict, Denial, Question};
use rikka_file_admin::Admin;
use rikka_file_operations::Resolution;

use rikka_app::prelude::*;
use rikka_format::format_bytes;
use rikka_ui::{DragAction, DragOffer, Element, View};
use rikka_widgets::column;

use crate::browser::accept_files;
use crate::clipboard;
use crate::frame;
use crate::places::Places;
use crate::services::Services;
use crate::tab::Tab;
use crate::tabs::Tabs;
use crate::window::dialog::{FormatStage, Formatting};
use crate::window::jobs::{self, Jobs};
use crate::window::menus::{Menu, Menus, Shown};
use crate::window::{
    Asking, Compressing, Converting, Dialog, Elevation, TABS, VideoCompression, WindowState,
};
use crate::wording;

const MENU_KEY: &str = "files-menu";
const DIALOG_KEY: &str = "files-dialog";
const QUESTION_KEY: &str = "files-question";
const DENIED_KEY: &str = "files-denied";
const STATUS_JOB: &str = "files-status-job";
const STATUS_FAILURE: &str = "files-status-failure";
const PACK_PASSWORD: &str = "files-pack-password";
const CONVERT_QUALITY: &str = "files-convert-quality";
const CONVERT_SIZE: &str = "files-convert-size";
const FORMAT_MISSING: &str = "files-format-missing";
const FORMAT_SCHEME: &str = "files-format-scheme";
const FORMAT_LABEL_ERROR: &str = "files-format-label-error";
const FORMAT_MEASURED: &str = "files-format-measured";
const FORMAT_UNMEASURED: &str = "files-format-unmeasured";
const FORMAT_LABEL_WIDTH: f32 = 150.0;
const SHEET_WIDTH: f32 = 440.0;
const FORMAT_SHEET_WIDTH: f32 = 500.0;

pub(crate) fn view(window: &WindowState) -> Element {
    if window.tabs.is_empty() {
        return Element::empty();
    }
    let question = window
        .jobs
        .showing()
        .and_then(|showing| showing.question.as_ref());
    frame::stage(
        column! {
            bar(window);
            rule();
            row! {
                sidebar(window);
                listing(window);
            }
            .grow(1.0);
            status(window);
            if let Some(shown) = window.menus.open() {
                overlay_menu(window, shown);
            }
            if let Some(shown) = window.dialog.showing() {
                for layer in dialog(&window.services, shown, window.dialog.key()) {
                    layer;
                }
            }
            if let Some(question) = question {
                for layer in asking(question) {
                    layer;
                }
            }
        }
        .fill(),
    )
}

pub(crate) fn strip(window: &WindowState) -> Option<Element> {
    if window.tabs.is_empty() {
        return None;
    }
    Some(
        tabs(window.tabs.active_index())
            .items(window.tabs.iter().map(Tab::strip))
            .in_caption()
            .on_select(|window: &mut WindowState, index| window.select_tab(index))
            .on_close(|window: &mut WindowState, index| window.close_tab(index))
            .on_new(WindowState::new_tab)
            .transfers(
                Transfer::group(TABS)
                    .take(|window: &mut WindowState, index| window.lift_tab(index))
                    .insert(|window: &mut WindowState, index, tab| window.land_tab(index, tab))
                    .tear_off(WindowState::tear_off_tab, false),
            )
            .on_finished(WindowState::close_if_no_tabs)
            .build(),
    )
}

fn bar(window: &WindowState) -> impl View {
    let tab = window.tabs.active();
    let can_go_up = window.services.vfs.parent_of(tab.at()).is_some();
    let navigation = tool_group([
        frame::step(
            MaterialSymbol::ARROW_BACK,
            Command::Back,
            WindowState::back,
            tab.history().can_go_back(),
        ),
        frame::step(
            MaterialSymbol::ARROW_FORWARD,
            Command::Forward,
            WindowState::forward,
            tab.history().can_go_forward(),
        ),
        frame::step(
            MaterialSymbol::ARROW_UPWARD,
            Command::Up,
            WindowState::up,
            can_go_up,
        ),
        frame::step(
            MaterialSymbol::REFRESH,
            Command::Refresh,
            WindowState::refresh_active,
            true,
        ),
    ])
    .gap(Space::HAIR)
    .priority(ToolPriority::Pinned);
    let search = search_field(tab.finding().text())
        .claims_focus(window.seeking())
        .on_change(WindowState::search)
        .on_blur(WindowState::sought)
        .width(200.0);
    toolbar()
        .gap(Space::SNUG)
        .padding(Inset::xy(10.0, 8.0))
        .control_size(ControlSize::Medium)
        .group(navigation)
        .flexible(
            frame::path_bar(
                tab.at(),
                tab.editing_path(),
                |window: &mut WindowState, at: Location| window.navigate_active(at),
                |tabs: &mut Tabs| tabs.active_mut().edit_path(true),
                |tabs: &mut Tabs| tabs.active_mut().edit_path(false),
                WindowState::path,
            ),
            frame::PATH_MIN,
        )
        .group(tool_group([tool_item(search)]).priority(ToolPriority::Pinned))
        .group(tool_group([
            view_tool(tab.mode()),
            menu_tool(
                MaterialSymbol::SORT,
                tr!("files.toolbar.sort"),
                window.sort_menu_items(),
            ),
            menu_tool(
                MaterialSymbol::MORE_VERT,
                tr!("files.toolbar.tools"),
                window.tool_menu_items(),
            ),
        ]))
}

fn view_tool(mode: ViewMode) -> ToolItem {
    const MODES: [ViewMode; 2] = [ViewMode::Icons, ViewMode::Details];
    let (symbol, other) = match mode {
        ViewMode::Icons => (MaterialSymbol::VIEW_LIST, ViewMode::Details),
        ViewMode::Details => (MaterialSymbol::GRID_VIEW, ViewMode::Icons),
    };
    let toggle = tool_button(symbol, wording::view_mode(other))
        .control_size(ControlSize::Medium)
        .on_press(move |window: &mut WindowState| window.view_as(other));
    tool_item(toggle).overflow([menu_item(tr!("files.toolbar.view"))
        .icon(MaterialSymbol::GRID_VIEW)
        .choices(
            MODES.map(wording::view_mode),
            MODES.iter().position(|each| *each == mode),
            |window: &mut WindowState, index: usize| {
                if let Some(mode) = MODES.get(index) {
                    window.view_as(*mode);
                }
            },
        )])
}

fn menu_tool(symbol: MaterialSymbol, label: Label, items: Vec<MenuItem>) -> ToolItem {
    tool_menu(symbol, label, move || items.clone())
        .control_size(ControlSize::Medium)
        .into()
}

fn sidebar(window: &WindowState) -> impl View {
    frame::places(
        Places::new(window.services.rows(), Some(window.tabs.active().at()))
            .on_open(|window: &mut WindowState, index| window.open_place(index, false))
            .on_open_tab(|window: &mut WindowState, index| window.open_place(index, true))
            .on_trailing(|window: &mut WindowState, index| window.detach(index))
            .on_context(|menus: &mut Menus, index, at| menus.show(Menu::Places { index, at }))
            .on_reorder(
                |window: &mut WindowState, moved: Location, before: Location| {
                    window.reorder(&moved, &before);
                },
            ),
    )
}

fn listing(window: &WindowState) -> impl View {
    let tab = window.tabs.active();
    let takes_files = tab.folder_allows().create;
    let browser = tab
        .browser(&window.services.cut)
        .on_open(|window: &mut WindowState, index| window.open(index))
        .on_open_tab(|window: &mut WindowState, index| window.open_beside(index))
        .on_select(
            |window: &mut WindowState, chosen: HashSet<usize>, focus: Option<usize>| {
                window.select(chosen, focus);
            },
        )
        .on_context(|menus: &mut Menus, at| {
            let pastable = clipboard::holds_files();
            menus.show(Menu::Context { at, pastable });
        })
        .on_sort(|window: &mut WindowState, key: SortKey| window.sort_listing(key))
        .on_visible(|window: &mut WindowState, range: Range<usize>| window.visible(range))
        .on_rename(|window: &mut WindowState, name: String| window.rename_to(&name))
        .on_rename_cancel(|tabs: &mut Tabs| tabs.active_mut().end_rename());
    let browser = match takes_files {
        true => browser.on_drop_into(
            |window: &mut WindowState, folder: usize, offer: DragOffer, action: DragAction| {
                window.drop_into(Some(folder), offer, action);
            },
        ),
        false => browser,
    };
    let elevatable = tab.is_denied() && tab.at().privileged().is_some() && Admin::is_available();
    let content = match elevatable {
        true => motion::swap(
            (DENIED_KEY, tab.id()),
            status_page(MaterialSymbol::LOCK, tr!("files.admin.denied-folder"))
                .action(
                    button(text(tr!("files.admin.open")))
                        .primary()
                        .on_press(WindowState::open_as_admin),
                )
                .grow(1.0),
        ),
        false => frame::browsing(tab, browser),
    };
    drop_zone(frame::listing(tab, window.tabs.active_index(), content))
        .content_first(true)
        .accepts(move |offer: &DragOffer| takes_files.then(|| accept_files(offer)).flatten())
        .on_drop(
            |window: &mut WindowState, offer: DragOffer, action: DragAction| {
                window.drop_into(None, offer, action);
            },
        )
        .grow(1.0)
        .fill_height()
}

fn status(window: &WindowState) -> impl View {
    let line = match window.jobs.showing() {
        Some(_) => motion::swap(
            STATUS_JOB,
            jobs::line(&window.jobs)
                .gap(Space::NORMAL)
                .align_items(Align::Center),
        ),
        None => match &window.tabs.active().failure {
            Some(failure) => motion::swap(
                STATUS_FAILURE,
                banner(failure.as_str())
                    .on_dismiss(tr!("files.job.dismiss"), WindowState::dismiss_failure),
            ),
            None => {
                let summary = window.summary();
                motion::swap(summary.clone(), text(summary).caption())
            }
        },
    };

    column! {
        rule();
        container(
            row! {
                line;
                spacer().grow(1.0);
            }
            .align_items(Align::Center),
        )
        .padding(Inset::xy(12.0, 6.0))
        .fill_width();
    }
}

fn overlay_menu(window: &WindowState, shown: Shown) -> Element {
    let anchor = match shown.menu {
        Menu::Context { at, .. } | Menu::Places { at, .. } => Anchor::at(at),
    };
    menu()
        .items(window.menu_items(shown.menu))
        .on_dismiss(Menus::close)
        .build()
        .keyed((MENU_KEY, shown.key))
        .anchored(anchor)
}

fn dialog(services: &Services, dialog: &Dialog, key: u64) -> Vec<Element> {
    let body = match dialog {
        Dialog::Properties { heading, lines } => column! {
            text(heading.as_str()).semibold();
            for (name, value) in lines {
                row! {
                    text(name.as_str()).caption().muted().width(120.0);
                    text(value.as_str()).caption().grow(1.0);
                }
                .gap(Space::NORMAL);
            }
        }
        .gap(Space::SNUG)
        .build(),
        Dialog::ConfirmDelete { items, admin } => column! {
            text(match admin {
                true => tr!("files.admin.confirm-delete"),
                false => tr!("files.dialog.confirm-delete"),
            })
            .semibold();
            text(match admin {
                true => tr!("files.admin.confirm-delete-detail", count = items.len()),
                false => tr!("files.dialog.confirm-delete-detail", count = items.len()),
            })
            .caption();
        }
        .gap(Space::NORMAL)
        .build(),
        Dialog::Elevate(elevation) => column! {
            text(tr!("files.admin.heading")).semibold();
            text(match elevation {
                Elevation::Create { at, folder: true } => {
                    tr!("files.admin.create-folder", name = &at.name())
                }
                Elevation::Create { at, folder: false } => {
                    tr!("files.admin.create-file", name = &at.name())
                }
                Elevation::Rename { at, name } => {
                    tr!("files.admin.rename", name = &at.name(), to = name.as_str())
                }
            })
            .caption();
        }
        .gap(Space::NORMAL)
        .build(),
        Dialog::ConfirmRun { program } => column! {
            text(tr!("files.dialog.confirm-run")).semibold();
            text(tr!("files.dialog.confirm-run-detail", name = &program.name())).caption();
        }
        .gap(Space::NORMAL)
        .build(),
        Dialog::Password {
            asking,
            typed,
            wrong,
        } => password_body(asking, typed, *wrong).build(),
        Dialog::Compress(sheet) => packing_body(sheet).build(),
        Dialog::Convert(sheet) => converting_body(sheet).build(),
        Dialog::CompressVideo(sheet) => video_compression_body(sheet).build(),
        Dialog::Format(sheet) => format_body(services, sheet),
    };

    let buttons = match dialog {
        Dialog::Properties { .. } => row! {
            spacer().grow(1.0);
            button(text(tr!("files.dialog.close")))
                .primary()
                .on_press(WindowState::dismiss);
        }
        .gap(Space::SNUG)
        .build(),
        Dialog::ConfirmDelete { .. } => row! {
            spacer().grow(1.0);
            button(text(tr!("files.dialog.cancel")))
                .ghost()
                .on_press(WindowState::dismiss);
            button(text(tr!("files.dialog.delete")))
                .danger()
                .on_press(WindowState::accept);
        }
        .gap(Space::SNUG)
        .build(),
        Dialog::ConfirmRun { .. } => choice(tr!("files.dialog.run"), false).build(),
        Dialog::Elevate(_) => choice(tr!("files.admin.continue"), false).build(),
        Dialog::Password { asking, .. } => choice(
            if asking.is_volume() {
                tr!("files.unlock.open")
            } else {
                tr!("files.locked.open")
            },
            false,
        )
        .build(),
        Dialog::Compress(sheet) => choice(
            tr!("files.compress.go"),
            sheet.name.text().trim().is_empty(),
        )
        .build(),
        Dialog::Convert(_) => choice(tr!("files.convert.go"), false).build(),
        Dialog::CompressVideo(_) => choice(tr!("files.compress-video.go"), false).build(),
        Dialog::Format(_) => Element::empty(),
    };
    let (width, buttons) = match dialog {
        Dialog::Format(_) => (FORMAT_SHEET_WIDTH, None),
        _ => (SHEET_WIDTH, Some(buttons)),
    };

    frame::sheet(
        width,
        (DIALOG_KEY, key),
        column! {
            body;
            if let Some(buttons) = buttons {
                buttons;
            }
        }
        .gap(Space::ROOMY)
        .padding(20.0),
        WindowState::dismiss,
    )
}

fn packing_body(sheet: &Compressing) -> impl View {
    let format = files_archive::OFFERS[sheet.format];
    column! {
        text(tr!("files.compress.heading", count = sheet.sources.len())).semibold();
        row! {
            text_field(&sheet.name)
                .placeholder(tr!("files.compress.name"))
                .autofocus(true)
                .on_change(|| {})
                .on_submit(WindowState::accept)
                .grow(1.0);
            combo(sheet.format)
                .options(
                    files_archive::OFFERS
                        .iter()
                        .map(|offered| format!(".{}", offered.extension())),
                )
                .on_select(|window: &mut WindowState, index| window.compress_format(index))
                .width(140.0);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center);
        row! {
            text(tr!("files.compress.level")).caption().muted().width(96.0);
            segmented(sheet.compression)
                .segments([
                    tr!("files.compress.level-default"),
                    tr!("files.compress.level-fastest"),
                    tr!("files.compress.level-best"),
                ])
                .on_select(|window: &mut WindowState, index| window.compress_level(index))
                .grow(1.0);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center);
        if format.supports_encryption() {
            motion::unfold(
                PACK_PASSWORD,
                text_field(&sheet.password)
                    .placeholder(tr!("files.compress.password"))
                    .secret(true)
                    .fill_width(),
            );
        }
    }
    .gap(Space::NORMAL)
}

fn converting_body(sheet: &Converting) -> impl View {
    let target = sheet.chosen();
    let sizes = target.sizes();
    column! {
        text(tr!("files.convert.heading", count = sheet.sources.len())).semibold();
        row! {
            text(tr!("files.convert.format")).caption().muted().width(96.0);
            combo(sheet.target)
                .options(sheet.targets.iter().map(|target| wording::conversion_choice(*target)))
                .on_select(|window: &mut WindowState, index| window.convert_format(index))
                .grow(1.0);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center);
        if target.is_lossy() {
            motion::unfold(
                CONVERT_QUALITY,
                row! {
                    text(tr!("files.convert.quality")).caption().muted().width(96.0);
                    segmented(sheet.quality)
                        .segments(Quality::ALL.map(wording::quality))
                        .on_select(|window: &mut WindowState, index| window.convert_quality(index))
                        .grow(1.0);
                }
                .gap(Space::SNUG)
                .align_items(Align::Center),
            );
        }
        if !sizes.is_empty() {
            motion::unfold(
                CONVERT_SIZE,
                row! {
                    text(tr!("files.convert.size")).caption().muted().width(96.0);
                    combo(sheet.size)
                        .options(sizes.iter().map(|scale| wording::scale(*scale)))
                        .on_select(|window: &mut WindowState, index| window.convert_size(index))
                        .grow(1.0);
                }
                .gap(Space::SNUG)
                .align_items(Align::Center),
            );
        }
    }
    .gap(Space::NORMAL)
}

fn video_compression_body(sheet: &VideoCompression) -> impl View {
    let chosen = sheet.compression;
    let quality = Quality::ALL
        .iter()
        .position(|quality| *quality == chosen.quality)
        .unwrap_or_default();
    let codec = Codec::ALL
        .iter()
        .position(|codec| *codec == chosen.codec)
        .unwrap_or_default();
    let size = Compression::SIZES
        .iter()
        .position(|scale| *scale == chosen.scale)
        .unwrap_or_default();
    column! {
        text(tr!("files.compress-video.heading", count = sheet.sources.len())).semibold();
        row! {
            text(tr!("files.compress-video.quality")).caption().muted().width(96.0);
            segmented(quality)
                .segments(Quality::ALL.map(wording::quality))
                .on_select(|window: &mut WindowState, index| window.compress_video_quality(index))
                .grow(1.0);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center);
        row! {
            text(tr!("files.compress-video.codec")).caption().muted().width(96.0);
            segmented(codec)
                .segments(Codec::ALL.map(Codec::name))
                .on_select(|window: &mut WindowState, index| window.compress_video_codec(index))
                .grow(1.0);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center);
        row! {
            text(tr!("files.compress-video.size")).caption().muted().width(96.0);
            combo(size)
                .options(Compression::SIZES.iter().map(|scale| wording::scale(*scale)))
                .on_select(|window: &mut WindowState, index| window.compress_video_size(index))
                .grow(1.0);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center);
        row! {
            text(tr!("files.compress-video.sound")).caption().muted().width(96.0);
            switch(chosen.sound)
                .on_toggle(|window: &mut WindowState, on: bool| window.compress_video_sound(on));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center);
    }
    .gap(Space::NORMAL)
}

fn format_body(services: &Services, sheet: &Formatting) -> Element {
    let page = match &sheet.stage {
        FormatStage::Choosing => format_choices(sheet).build(),
        FormatStage::Confirming => format_warning(sheet).build(),
        FormatStage::Running => format_running(services, sheet).build(),
        FormatStage::Finished => {
            format_result(tr!("files.format.finished", name = &sheet.name), None).build()
        }
        FormatStage::Failed(reason) => format_result(
            tr!("files.format.failed", name = &sheet.name),
            Some(reason.as_str()),
        )
        .build(),
    };
    page_stack(sheet.stage.page(), page).fill_width().build()
}

fn format_row(label: Label, control: impl View) -> impl View {
    row! {
        text(label).caption().muted().width(FORMAT_LABEL_WIDTH);
        control;
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
}

fn format_choices(sheet: &Formatting) -> impl View {
    let clusters = sheet.clusters();
    let label_error = sheet.label_check().err();
    let schemes = sheet.schemes();
    let filesystem = sheet
        .offers
        .iter()
        .position(|offer| *offer == sheet.filesystem)
        .unwrap_or_default();
    let cluster = sheet
        .cluster
        .and_then(|chosen| clusters.iter().position(|each| *each == chosen))
        .map_or(0, |index| index + 1);
    let cluster_options = std::iter::once(wording::default_cluster(sheet.default_cluster()))
        .chain(clusters.iter().map(|cluster| wording::cluster(*cluster)));
    let offers = sheet
        .offers
        .iter()
        .map(|offer| wording::filesystem_offer(*offer, sheet.missing.contains_key(offer)));
    column! {
        text(tr!("files.format.heading", name = &sheet.name)).semibold();
        format_row(
            tr!("files.format.capacity"),
            text(wording::size_detailed(sheet.capacity)).caption().grow(1.0),
        );
        format_row(
            tr!("files.format.filesystem"),
            combo(filesystem)
                .options(offers)
                .on_select(|window: &mut WindowState, index| window.format_filesystem(index))
                .grow(1.0),
        );
        if let Some(utility) = sheet.missing_utility() {
            motion::unfold(
                FORMAT_MISSING,
                text(tr!("files.format.missing", utility = utility))
                    .caption()
                    .color(TextColor::Danger),
            );
        }
        format_row(
            tr!("files.format.cluster"),
            combo(cluster)
                .options(cluster_options)
                .on_select(|window: &mut WindowState, index| window.format_cluster(index))
                .grow(1.0),
        );
        if let Some(chosen) = sheet.scheme() {
            motion::unfold(
                FORMAT_SCHEME,
                format_row(
                    tr!("files.format.scheme"),
                    segmented(schemes.iter().position(|scheme| *scheme == chosen).unwrap_or_default())
                        .segments(schemes.iter().map(|scheme| scheme.name()))
                        .on_select(|window: &mut WindowState, index| window.format_scheme(index))
                        .grow(1.0),
                ),
            );
        }
        format_row(
            tr!("files.format.label"),
            text_field(&sheet.label)
                .placeholder(tr!("files.format.label-none"))
                .error(label_error.is_some())
                .on_change(|| {})
                .on_submit(WindowState::accept)
                .grow(1.0),
        );
        if let Some(error) = &label_error {
            motion::unfold(
                FORMAT_LABEL_ERROR,
                text(wording::label_error(error))
                    .caption()
                    .color(TextColor::Danger),
            );
        }
        format_row(
            tr!("files.format.quick"),
            switch(sheet.quick)
                .on_toggle(|window: &mut WindowState, on: bool| window.format_quick(on)),
        );
        choice(tr!("files.format.start"), sheet.request().is_none());
    }
    .gap(Space::NORMAL)
}

fn format_warning(sheet: &Formatting) -> impl View {
    let label = sheet.label_check().unwrap_or_default();
    column! {
        text(tr!("files.format.warning", name = &sheet.name)).semibold();
        text(wording::format_summary(sheet.filesystem, &label, sheet.quick))
            .caption()
            .muted();
        row! {
            spacer().grow(1.0);
            button(text(tr!("files.format.back")))
                .ghost()
                .on_press(WindowState::format_back);
            button(text(tr!("files.format.confirm")))
                .danger()
                .on_press(WindowState::accept);
        }
        .gap(Space::SNUG);
    }
    .gap(Space::NORMAL)
}

fn format_running(services: &Services, sheet: &Formatting) -> impl View {
    let fraction = services.progress(sheet.target.block());
    column! {
        text(match sheet.quick {
            true => tr!("files.format.running", name = &sheet.name),
            false => tr!("files.format.erasing", name = &sheet.name),
        })
        .semibold();
        match fraction {
            Some(fraction) => motion::swap(
                FORMAT_MEASURED,
                progress(fraction as f32).fill_width(),
            ),
            None => motion::swap(FORMAT_UNMEASURED, progress_indeterminate().fill_width()),
        }
    }
    .gap(Space::ROOMY)
}

fn format_result(heading: Label, reason: Option<&str>) -> impl View {
    column! {
        text(heading).semibold();
        if let Some(reason) = reason {
            text(reason).caption().color(TextColor::Danger);
        }
        row! {
            spacer().grow(1.0);
            button(text(tr!("files.dialog.close")))
                .primary()
                .on_press(WindowState::accept);
        };
    }
    .gap(Space::NORMAL)
}

fn password_body(asking: &Asking, typed: &TextDocument, wrong: bool) -> impl View {
    let words = |volume: &'static str, file: &'static str| {
        if asking.is_volume() { volume } else { file }
    };
    column! {
        text(tr!(
            words("files.unlock.heading", "files.locked.heading"),
            name = &asking.name(),
        ))
        .semibold();
        text(Label::translated(words("files.unlock.detail", "files.locked.detail")))
            .caption()
            .muted();
        text_field(typed)
            .placeholder(Label::translated(words(
                "files.unlock.passphrase",
                "files.locked.password",
            )))
            .secret(true)
            .autofocus(true)
            .error(wrong)
            .on_submit(WindowState::accept)
            .fill_width();
        if wrong {
            text(Label::translated(words("files.unlock.wrong", "files.locked.wrong")))
                .caption()
                .color(TextColor::Danger);
        }
    }
    .gap(Space::NORMAL)
}

fn choice(accept: Label, blocked: bool) -> impl View {
    row! {
        spacer().grow(1.0);
        button(text(tr!("files.dialog.cancel")))
            .ghost()
            .on_press(WindowState::dismiss);
        button(text(accept))
            .primary()
            .enabled(!blocked)
            .on_press(WindowState::accept);
    }
    .gap(Space::SNUG)
}

fn asking(question: &Question) -> Vec<Element> {
    match question {
        Question::Conflict(conflict) => collision(conflict),
        Question::Denied(denial) => refusal(denial),
    }
}

fn refusal(denial: &Denial) -> Vec<Element> {
    let name = denial.at.name();
    let (heading, detail, proceed) = match denial.permanent {
        true => (
            tr!("files.admin.untrashable", name = &name),
            tr!("files.admin.untrashable-detail"),
            button(text(tr!("files.admin.erase"))).danger(),
        ),
        false => (
            tr!("files.admin.denied", name = &name),
            tr!("files.admin.denied-detail"),
            button(text(tr!("files.admin.continue"))).primary(),
        ),
    };
    frame::sheet(
        520.0,
        (QUESTION_KEY, "denied"),
        column! {
            text(heading).semibold();
            text(detail).caption().muted();
            row! {
                button(text(tr!("files.conflict.skip-all")))
                    .ghost()
                    .small()
                    .on_press(|jobs: &mut Jobs| jobs.resolve(Resolution::Skip, true));
                spacer().grow(1.0);
                button(text(tr!("files.conflict.skip")))
                    .ghost()
                    .on_press(|jobs: &mut Jobs| jobs.resolve(Resolution::Skip, false));
                proceed.on_press(|jobs: &mut Jobs| jobs.resolve(Resolution::Elevate, true));
            }
            .gap(Space::SNUG)
            .align_items(Align::Center);
        }
        .gap(Space::ROOMY)
        .padding(20.0),
        |jobs: &mut Jobs| jobs.cancel(),
    )
}

fn collision(question: &Conflict) -> Vec<Element> {
    let describe = |entry: &files_core::Entry| {
        tr!(
            "files.conflict.detail",
            size = &format_bytes(entry.size),
            modified = &files_core::format::timestamp(entry.modified),
        )
    };
    frame::sheet(
        520.0,
        (QUESTION_KEY, "conflict"),
        column! {
            text(tr!("files.conflict.exists", name = &question.source.name)).semibold();
            column! {
                row! {
                    text(tr!("files.conflict.source")).caption().muted().width(110.0);
                    text(describe(&question.source)).caption();
                }
                .gap(Space::SNUG);
                row! {
                    text(tr!("files.conflict.existing")).caption().muted().width(110.0);
                    text(describe(&question.existing)).caption();
                }
                .gap(Space::SNUG);
            }
            .gap(Space::TIGHT);
            row! {
                button(text(tr!("files.conflict.skip-all")))
                    .ghost()
                    .small()
                    .on_press(|jobs: &mut Jobs| jobs.resolve(Resolution::Skip, true));
                spacer().grow(1.0);
                button(text(tr!("files.conflict.skip")))
                    .ghost()
                    .on_press(|jobs: &mut Jobs| jobs.resolve(Resolution::Skip, false));
                button(text(tr!("files.conflict.keep")))
                    .secondary()
                    .on_press(|jobs: &mut Jobs| jobs.resolve(Resolution::Keep, false));
                button(text(tr!("files.conflict.replace")))
                    .primary()
                    .on_press(|jobs: &mut Jobs| jobs.resolve(Resolution::Replace, false));
            }
            .gap(Space::SNUG)
            .align_items(Align::Center);
        }
        .gap(Space::ROOMY)
        .padding(20.0),
        |jobs: &mut Jobs| jobs.cancel(),
    )
}
