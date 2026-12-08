use rikka_app::prelude::*;
use rikka_ui::{Element, View};
use rikka_widgets::column;

use files_media::Outcome;

use crate::media::{Candidate, MediaState, Page, Picked, Prompt, Run};
use crate::wording;

const STAGE: &str = "files-media-stage";
const PROMPT: &str = "files-media-prompt";
const NOTICE: &str = "files-media-notice";
const PHASE: &str = "files-media-phase";
const MEASURED: &str = "files-media-measured";
const UNMEASURED: &str = "files-media-unmeasured";
const IMAGE_DETAIL: &str = "files-media-image-detail";
const PROMPT_WIDTH: f32 = 440.0;
const ICON_SIZE: f32 = 40.0;
const IMAGE_ICON_SIZE: f32 = 28.0;

pub(super) fn view(media: &MediaState) -> Element {
    let candidates = media.candidates();
    let (page, body) = match &media.run {
        None => (
            0,
            match media.page {
                Page::Write => write_form(media, &candidates).build(),
                Page::Backup => backup_form(media, &candidates).build(),
            },
        ),
        Some(run) => match &run.status.outcome {
            None => (1, running(run).build()),
            Some(outcome) => (2, result(run, outcome).build()),
        },
    };
    column! {
        if media.run.is_none() {
            container(
                segmented(Page::ALL.iter().position(|page| *page == media.page).unwrap_or_default())
                    .segments([tr!("files.media.write"), tr!("files.media.backup")])
                    .on_select(|media: &mut MediaState, index| media.show_page(index))
                    .fill_width(),
            )
            .padding(Inset::xy(20.0, 14.0))
            .fill_width();
        }
        if let Some(notice) = &media.notice {
            motion::unfold(
                NOTICE,
                container(
                    banner(notice.as_str())
                        .on_dismiss(tr!("files.job.dismiss"), MediaState::dismiss_notice),
                )
                .padding(Inset::xy(20.0, 0.0))
                .fill_width(),
            );
        }
        page_stack((page, Page::ALL.iter().position(|each| *each == media.page).unwrap_or_default()), body)
            .named(STAGE)
            .grow(1.0)
            .fill_width();
        if let Some(prompt) = media.prompt {
            for layer in prompt_sheet(media, &candidates, prompt) {
                layer;
            }
        }
    }
    .fill()
    .build()
}

fn write_form(media: &MediaState, candidates: &[Candidate]) -> impl View {
    column! {
        scrollable(
            column! {
                section(tr!("files.media.image"), image_card(media));
                section(tr!("files.media.target"), disk_list(media, candidates));
                section(
                    tr!("files.media.options"),
                    row! {
                        text(tr!("files.media.verify")).grow(1.0);
                        switch(media.verify)
                            .on_toggle(|media: &mut MediaState, on: bool| media.toggle_verify(on));
                    }
                    .gap(Space::SNUG)
                    .align_items(Align::Center),
                );
            }
            .gap(Space::ROOMY)
            .padding(Inset::xy(20.0, 4.0))
            .fill_width(),
        )
        .grow(1.0);
        footer(tr!("files.media.start-write"), media.can_start(candidates), true);
    }
    .fill()
}

fn backup_form(media: &MediaState, candidates: &[Candidate]) -> impl View {
    let target = media.backup_to.as_ref().map_or_else(
        || tr!("files.media.no-target"),
        |target| Label::from(target.path.display().to_string()),
    );
    column! {
        scrollable(
            column! {
                section(tr!("files.media.source"), disk_list(media, candidates));
                section(
                    tr!("files.media.save-to"),
                    row! {
                        text(target).caption().grow(1.0);
                        button(text(tr!("files.media.choose")))
                            .secondary()
                            .on_press(MediaState::choose_backup_target);
                    }
                    .gap(Space::SNUG)
                    .align_items(Align::Center),
                );
            }
            .gap(Space::ROOMY)
            .padding(Inset::xy(20.0, 4.0))
            .fill_width(),
        )
        .grow(1.0);
        footer(tr!("files.media.start-backup"), media.can_start(candidates), false);
    }
    .fill()
}

fn image_card(media: &MediaState) -> impl View {
    let (name, detail) = match &media.image {
        None => (tr!("files.media.no-image"), None),
        Some(Picked::Inspecting(path)) => (
            Label::from(file_name(path)),
            Some((tr!("files.media.inspecting"), false)),
        ),
        Some(Picked::Ready(image)) => (
            Label::from(file_name(&image.path)),
            Some((Label::from(wording::image_detail(image)), false)),
        ),
        Some(Picked::Unreadable { path, reason }) => (
            Label::from(file_name(path)),
            Some((Label::from(reason.clone()), true)),
        ),
    };
    row! {
        icon(MaterialSymbol::ALBUM)
            .extent(Length::px(IMAGE_ICON_SIZE))
            .color(palette().text_muted);
        column! {
            text(name).semibold();
            if let Some((detail, failed)) = detail {
                motion::swap(
                    (IMAGE_DETAIL, failed),
                    text(detail).caption().color(if failed { TextColor::Danger } else { TextColor::Muted }),
                );
            }
        }
        .gap(Space::TIGHT)
        .grow(1.0);
        button(text(tr!("files.media.choose")))
            .secondary()
            .on_press(MediaState::choose_image);
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center)
}

fn disk_list(media: &MediaState, candidates: &[Candidate]) -> impl View {
    let selected = media.chosen.as_ref().and_then(|chosen| {
        candidates
            .iter()
            .position(|candidate| candidate.disk.id == *chosen)
    });
    column! {
        if candidates.is_empty() {
            text(tr!("files.media.no-drives")).caption().muted();
        } else {
            list(candidates.iter().map(disk_item))
                .selected(selected)
                .on_select(|media: &mut MediaState, index: usize| media.choose_disk(index));
        }
        checkbox(media.show_all)
            .label(text(tr!("files.media.all-drives")).caption())
            .on_toggle(|media: &mut MediaState, all: bool| media.toggle_all(all));
    }
    .gap(Space::NORMAL)
}

fn disk_item(candidate: &Candidate) -> ListItem {
    let disk = &candidate.disk;
    let item = list_item(wording::disk(disk))
        .icon(match disk.kind {
            files_drives::DriveKind::Removable => MaterialSymbol::USB,
            _ => MaterialSymbol::HARD_DRIVE,
        })
        .secondary(wording::disk_detail(disk))
        .enabled(candidate.blocker.is_none())
        .keyed(disk.id.as_str());
    match candidate.blocker {
        Some(blocker) => item.trailing(wording::blocker(blocker)),
        None => item,
    }
}

fn footer(label: Label, enabled: bool, destructive: bool) -> impl View {
    let start = button(text(label))
        .enabled(enabled)
        .on_press(MediaState::begin);
    let start = if destructive {
        start.danger()
    } else {
        start.primary()
    };
    column! {
        rule();
        row! {
            spacer().grow(1.0);
            start;
        }
        .padding(Inset::xy(20.0, 12.0));
    }
    .fill_width()
}

fn running(run: &Run) -> impl View {
    let status = &run.status;
    column! {
        spacer().grow(1.0);
        motion::roll(
            (PHASE, wording::media_phase_key(run, status.phase)),
            text(wording::media_phase(run, status.phase)).title(),
        );
        text(wording::disk_summary(&run.disk)).caption().muted();
        match status.fraction() {
            Some(fraction) => motion::swap(MEASURED, progress(fraction as f32).fill_width()),
            None => motion::swap(UNMEASURED, progress_indeterminate().fill_width()),
        }
        text(wording::media_progress(status))
            .caption()
            .tabular()
            .odometer(Counting::Value(status.done as f64));
        row! {
            spacer().grow(1.0);
            button(text(tr!("files.media.cancel")))
                .ghost()
                .on_press(MediaState::ask_abort);
        };
        spacer().grow(1.0);
    }
    .gap(Space::NORMAL)
    .padding(Inset::xy(32.0, 20.0))
    .fill()
}

fn result(run: &Run, outcome: &Outcome) -> impl View {
    let palette = palette();
    let (symbol, color) = match outcome {
        Outcome::Finished => (MaterialSymbol::CHECK_CIRCLE, palette.success),
        Outcome::Cancelled => (MaterialSymbol::CANCEL, palette.warning),
        Outcome::Failed(_) => (MaterialSymbol::ERROR, palette.danger),
    };
    let succeeded = *outcome == Outcome::Finished;
    column! {
        spacer().grow(1.0);
        icon(symbol).extent(Length::px(ICON_SIZE)).color(color);
        text(wording::media_heading(run.page, outcome)).title();
        if let Some(detail) = wording::media_detail(run.page, &run.disk, outcome) {
            text(detail).caption().muted();
        }
        row! {
            spacer().grow(1.0);
            button(text(tr!("files.media.again")))
                .ghost()
                .on_press(MediaState::again);
            if succeeded {
                button(text(match run.ejected {
                    true => tr!("files.media.ejected"),
                    false => tr!("files.media.eject"),
                }))
                .secondary()
                .enabled(!run.ejected)
                .on_press(MediaState::eject);
            }
            button(text(tr!("files.media.close")))
                .primary()
                .on_press(MediaState::close);
        }
        .gap(Space::SNUG);
        spacer().grow(1.0);
    }
    .gap(Space::NORMAL)
    .padding(Inset::xy(32.0, 20.0))
    .fill()
}

fn prompt_sheet(media: &MediaState, candidates: &[Candidate], prompt: Prompt) -> Vec<Element> {
    let (heading, detail, confirm) = match prompt {
        Prompt::Erase => {
            let disk = media.chosen_in(candidates);
            (
                tr!(
                    "files.media.erase-heading",
                    name = &disk.map(wording::disk).unwrap_or_default()
                ),
                disk.map(wording::disk_summary).unwrap_or_default(),
                tr!("files.media.erase-confirm"),
            )
        }
        Prompt::Abort => (
            tr!("files.media.abort-heading"),
            wording::abort_detail(media.run.as_ref().map(|run| run.page)),
            tr!("files.media.abort-confirm"),
        ),
    };
    rikka_widgets::sheet(
        column! {
            text(heading).semibold();
            text(detail).caption().muted();
            row! {
                spacer().grow(1.0);
                button(text(match prompt {
                    Prompt::Erase => tr!("files.dialog.cancel"),
                    Prompt::Abort => tr!("files.media.keep-going"),
                }))
                .ghost()
                .on_press(MediaState::dismiss_prompt);
                button(text(confirm))
                    .danger()
                    .on_press(MediaState::confirm);
            }
            .gap(Space::SNUG);
        }
        .gap(Space::NORMAL)
        .padding(20.0)
        .fill_width(),
    )
    .width(PROMPT_WIDTH)
    .keyed((PROMPT, prompt == Prompt::Erase))
    .on_dismiss(MediaState::dismiss_prompt)
    .with_scrim()
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
