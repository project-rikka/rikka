use std::sync::Arc;

use browser_devtools::ColorSchemeSimulation;
use rikka_app::prelude::*;

use crate::dock::Placement;
use crate::panel::Panel;
use crate::toolbox::{Frame, Status, Toolbox};
use crate::widgets::{BAR, GLYPH, glyph, separator, toggle};

pub(crate) fn view(toolbox: &Toolbox) -> Element {
    let body = match toolbox.status() {
        Status::Connecting => motion::swap(
            "connecting",
            container(spinner().extent(Length::px(20.0)))
                .center()
                .fill(),
        ),
        Status::Failed(reason) => motion::swap(
            "failed",
            status_page(
                MaterialSymbol::WARNING,
                tr!("devtools.toolbox.failed", reason = reason.as_str()),
            )
            .tint(palette().danger)
            .action(
                button(text(tr!("devtools.toolbox.retry")))
                    .secondary()
                    .on_press(|toolbox: &mut Toolbox| toolbox.connect()),
            ),
        ),
        Status::Closed => motion::swap(
            "closed",
            status_page(MaterialSymbol::LINK_OFF, tr!("devtools.toolbox.closed")),
        ),
        Status::Ready => motion::swap(("panel", toolbox.panel() as u8), panel_area(toolbox)),
    };
    let notice = toolbox.notice().map(|notice| {
        motion::unfold(
            "notice",
            banner(notice.to_owned())
                .on_dismiss(tr!("devtools.toolbox.dismiss"), |toolbox: &mut Toolbox| {
                    toolbox.dismiss_notice()
                }),
        )
    });
    container(
        column_of([
            component(|toolbox: &Toolbox| toolbox, toolbar),
            rule().any(),
            column_of(notice.into_iter().map(View::any))
                .fill_width()
                .any(),
            body.fill(),
        ])
        .fill(),
    )
    .background(palette().background)
    .fill()
    .on_chord(Key::Escape, Modifiers::NONE, |toolbox: &mut Toolbox| {
        toolbox.toggle_split_console()
    })
    .on_chord(
        Key::Char('['),
        Modifiers::CONTROL,
        |toolbox: &mut Toolbox| toolbox.cycle(false),
    )
    .on_chord(
        Key::Char(']'),
        Modifiers::CONTROL,
        |toolbox: &mut Toolbox| toolbox.cycle(true),
    )
    .any()
}

fn panel_area(toolbox: &Toolbox) -> Element {
    let main = panel(toolbox, toolbox.panel());
    if !toolbox.split_console() {
        return main;
    }
    split(
        Axis::Vertical,
        toolbox.split_ratio(),
        main,
        component_with(
            |toolbox: &Toolbox| &toolbox.console,
            toolbox.preferences(),
            crate::console::view,
        ),
    )
    .on_resize(|toolbox: &mut Toolbox, ratio: f32| toolbox.resize_split(ratio))
    .fill()
    .any()
}

fn panel(toolbox: &Toolbox, panel: Panel) -> Element {
    match panel {
        Panel::Inspector => component(|toolbox: &Toolbox| toolbox, crate::inspector::view),
        Panel::Console => component_with(
            |toolbox: &Toolbox| &toolbox.console,
            toolbox.preferences(),
            crate::console::view,
        ),
        Panel::Debugger => component(|toolbox: &Toolbox| toolbox, crate::debugger::view),
        Panel::Network => component_with(
            |toolbox: &Toolbox| &toolbox.network,
            toolbox.preferences(),
            crate::network::view,
        ),
        Panel::StyleEditor => component(
            |toolbox: &Toolbox| &toolbox.style_editor,
            crate::style_editor::view,
        ),
        Panel::Performance => component(
            |toolbox: &Toolbox| &toolbox.performance,
            crate::performance::view,
        ),
        Panel::Memory => component(|toolbox: &Toolbox| &toolbox.memory, crate::memory::view),
        Panel::Storage => component(|toolbox: &Toolbox| &toolbox.storage, crate::storage::view),
        Panel::Accessibility => component(
            |toolbox: &Toolbox| &toolbox.accessibility,
            crate::accessibility::view,
        ),
        Panel::Application => component(
            |toolbox: &Toolbox| &toolbox.application,
            crate::application::view,
        ),
        Panel::Settings => component(|toolbox: &Toolbox| toolbox, crate::settings::view),
    }
    .fill()
    .any()
}

fn toolbar(toolbox: &Toolbox) -> Element {
    let tools = Panel::TOOLS;
    let selected = tools.iter().position(|panel| *panel == toolbox.panel());
    let tabs = lazy_row(tools.len(), move |slot| {
        let panel = tools[slot.index];
        container(
            row_of([
                icon(panel.symbol()).extent(Length::px(GLYPH - 2.0)).any(),
                text(panel.title()).label().no_wrap().any(),
            ])
            .gap(Space::TIGHT)
            .align_items(Align::Center),
        )
        .padding(Inset::xy(Space::SNUG, Space::NONE))
        .align_y(Align::Center)
        .height(Length::FILL)
        .tooltip(panel.shortcut().map_or_else(
            || Tooltip::new(panel.title()),
            |chord| Tooltip::new(panel.title()).shortcut(crate::widgets::chord(chord)),
        ))
    })
    .selected(selected)
    .lit(true)
    .on_select(move |toolbox: &mut Toolbox, at: usize| toolbox.select(tools[at]))
    .height(Length::FILL)
    .grow(1.0)
    .min_width(0.0);
    let overlays = toolbox.overlays();
    let picking = toolbox.is_picking();
    let responsive = toolbox.responsive.is_on();
    let frames = Arc::clone(toolbox.frames());
    let row = row_of([
        toggle(MaterialSymbol::ARROW_SELECTOR_TOOL, picking)
            .on_press(|toolbox: &mut Toolbox| toolbox.toggle_picking())
            .tooltip(
                Tooltip::new(tr!("devtools.toolbox.pick"))
                    .shortcut(crate::widgets::chord("Ctrl+Shift+C")),
            ),
        separator(),
        tabs.any(),
        separator(),
        frame_picker(&frames, toolbox.selected_frame()),
        toggle(MaterialSymbol::DEVICES, responsive)
            .on_press(|toolbox: &mut Toolbox| toolbox.toggle_responsive())
            .tooltip(
                Tooltip::new(tr!("devtools.toolbox.responsive"))
                    .shortcut(crate::widgets::chord("Ctrl+Shift+M")),
            ),
        glyph(MaterialSymbol::PHOTO_CAMERA)
            .on_press(|toolbox: &mut Toolbox| toolbox.screenshot(false))
            .tooltip(tr!("devtools.toolbox.screenshot")),
        toggle(MaterialSymbol::STRAIGHTEN, overlays.rulers)
            .on_press(|toolbox: &mut Toolbox| {
                toolbox.toggle_overlay(|overlays| overlays.rulers = !overlays.rulers)
            })
            .tooltip(tr!("devtools.toolbox.rulers")),
        toggle(MaterialSymbol::SQUARE_FOOT, overlays.measuring)
            .on_press(|toolbox: &mut Toolbox| {
                toolbox.toggle_overlay(|overlays| overlays.measuring = !overlays.measuring)
            })
            .tooltip(tr!("devtools.toolbox.measure")),
        separator(),
        menu_button(
            icon(MaterialSymbol::MORE_HORIZ).extent(Length::px(GLYPH)),
            toolbox_menu,
        )
        .ghost()
        .icon_only()
        .small()
        .focusless()
        .align_end()
        .tooltip(tr!("devtools.toolbox.options")),
        glyph(MaterialSymbol::CLOSE)
            .on_press(|toolbox: &mut Toolbox| toolbox.close())
            .tooltip(
                Tooltip::new(tr!("devtools.toolbox.close")).shortcut(crate::widgets::chord("F12")),
            ),
    ])
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::TIGHT, Space::NONE))
    .fill();
    container(row)
        .height(BAR)
        .fill_width()
        .background(palette().surface)
        .any()
}

fn frame_picker(frames: &Arc<Vec<Frame>>, selected: Option<&str>) -> Element {
    let frames: Vec<Frame> = frames
        .iter()
        .filter(|frame| frame.target.kind == browser_devtools::TargetKind::Frame)
        .cloned()
        .collect();
    if frames.is_empty() {
        return spacer().width(0.0).any();
    }
    let selected = selected.map(str::to_owned);
    menu_button(
        icon(MaterialSymbol::SELECT_WINDOW).extent(Length::px(GLYPH)),
        move || {
            let mut items = vec![
                menu_item(tr!("devtools.toolbox.top-frame"))
                    .selected(selected.is_none())
                    .on_press(|toolbox: &mut Toolbox| toolbox.select_frame(None)),
                menu_separator(),
            ];
            items.extend(frames.iter().map(|frame| {
                let actor = frame.target.actor.as_str().to_owned();
                let chosen = selected.as_deref() == Some(actor.as_str());
                menu_item(frame.target.label().to_owned())
                    .selected(chosen)
                    .on_press(move |toolbox: &mut Toolbox| {
                        toolbox.select_frame(Some(actor.clone()))
                    })
            }));
            items
        },
    )
    .ghost()
    .icon_only()
    .small()
    .focusless()
    .tooltip(tr!("devtools.toolbox.frames"))
}

fn toolbox_menu(toolbox: &mut Toolbox) -> Vec<MenuItem> {
    let placement = toolbox.placement();
    let emulation = toolbox.emulation().clone();
    let dock = |label: Label, target: Placement, symbol: MaterialSymbol| {
        menu_item(label)
            .icon(symbol)
            .selected(placement == target)
            .on_press(move |toolbox: &mut Toolbox| toolbox.place(target))
    };
    let scheme = |label: Label, scheme: ColorSchemeSimulation| {
        menu_item(label)
            .selected(emulation.color_scheme == scheme)
            .on_press(move |toolbox: &mut Toolbox| {
                toolbox.emulate(|emulation| emulation.color_scheme = scheme)
            })
    };
    vec![
        menu_header(tr!("devtools.toolbox.dock")),
        dock(
            tr!("devtools.toolbox.dock-bottom"),
            Placement::Bottom,
            MaterialSymbol::BOTTOM_PANEL_OPEN,
        ),
        dock(
            tr!("devtools.toolbox.dock-right"),
            Placement::Right,
            MaterialSymbol::RIGHT_PANEL_OPEN,
        ),
        dock(
            tr!("devtools.toolbox.dock-left"),
            Placement::Left,
            MaterialSymbol::LEFT_PANEL_OPEN,
        ),
        dock(
            tr!("devtools.toolbox.dock-window"),
            Placement::Window,
            MaterialSymbol::OPEN_IN_NEW,
        ),
        menu_separator(),
        menu_item(tr!("devtools.toolbox.split-console"))
            .shortcut("Esc")
            .selected(toolbox.split_console())
            .on_press(|toolbox: &mut Toolbox| toolbox.toggle_split_console()),
        menu_item(tr!("devtools.toolbox.disable-javascript"))
            .selected(emulation.javascript_disabled)
            .on_press(|toolbox: &mut Toolbox| {
                toolbox.emulate(|emulation| {
                    emulation.javascript_disabled = !emulation.javascript_disabled
                })
            }),
        menu_item(tr!("devtools.toolbox.color-scheme"))
            .submenu(true)
            .items([
                scheme(
                    tr!("devtools.toolbox.scheme-none"),
                    ColorSchemeSimulation::None,
                ),
                scheme(
                    tr!("devtools.toolbox.scheme-light"),
                    ColorSchemeSimulation::Light,
                ),
                scheme(
                    tr!("devtools.toolbox.scheme-dark"),
                    ColorSchemeSimulation::Dark,
                ),
            ]),
        menu_item(tr!("devtools.toolbox.print-media"))
            .selected(emulation.print)
            .on_press(|toolbox: &mut Toolbox| {
                toolbox.emulate(|emulation| emulation.print = !emulation.print)
            }),
        menu_item(tr!("devtools.toolbox.full-screenshot"))
            .icon(MaterialSymbol::FULLSCREEN)
            .on_press(|toolbox: &mut Toolbox| toolbox.screenshot(true)),
        menu_separator(),
        menu_item(tr!("devtools.toolbox.reload"))
            .shortcut("Ctrl+R")
            .on_press(|toolbox: &mut Toolbox| toolbox.reload(false)),
        menu_item(tr!("devtools.toolbox.hard-reload"))
            .shortcut("Ctrl+Shift+R")
            .on_press(|toolbox: &mut Toolbox| toolbox.reload(true)),
        menu_separator(),
        menu_item(tr!("devtools.panel.settings"))
            .icon(MaterialSymbol::SETTINGS)
            .shortcut("F1")
            .on_press(|toolbox: &mut Toolbox| toolbox.select(Panel::Settings)),
        menu_item(tr!("devtools.toolbox.documentation"))
            .icon(MaterialSymbol::HELP)
            .on_press(|toolbox: &mut Toolbox| {
                toolbox.open_url("https://firefox-source-docs.mozilla.org/devtools-user/")
            }),
    ]
}
