use animate_fluid::Pour;
use animate_shader_editor::HeaderTools;
use animate_sheet::HoldSpan;
use animate_timeline::{Dope, Names, playhead};
use rikka_app::prelude::*;
use rikka_widgets::column;

use crate::animate::{Animate, DockLayout, DockTab, sound_editing, workshop};
use crate::bar;
use crate::command::Command;
use crate::wording;

const TABS: [DockTab; 3] = [DockTab::Timeline, DockTab::Effects, DockTab::Sound];

pub(crate) fn dock(animate: &Animate) -> impl View {
    let dock = animate.dock();
    let layout = dock.layout();
    let effects_tools = dock
        .shows_effects()
        .then(|| animate_shader_editor::header_tools(shader_desk(animate)));
    let content = match layout {
        DockLayout::TimelineBesideEffects => halves(
            Axis::Horizontal,
            &dock.ratio,
            timeline(animate),
            effects(animate),
        ),
        DockLayout::TimelineOverSound => halves(
            Axis::Vertical,
            &dock.stack,
            timeline(animate),
            sound(animate),
        ),
        DockLayout::Tab(DockTab::Timeline) => timeline(animate).any(),
        DockLayout::Tab(DockTab::Effects) => effects(animate).any(),
        DockLayout::Tab(DockTab::Sound) => sound(animate).any(),
    };
    let (header, popup) = header(animate, effects_tools);
    let mut parts = vec![bar::bar(animate).any(), rule().any(), header.any()];
    parts.extend(popup);
    parts.push(rule().any());
    parts.push(
        container(motion::swap(layout, content))
            .grow(1.0)
            .fill_width()
            .any(),
    );
    column_of(parts).fill()
}

fn header(animate: &Animate, effects_tools: Option<HeaderTools>) -> (Toolbar, Option<Element>) {
    let mut header = toolbar()
        .divided()
        .gap(Space::TIGHT)
        .padding(Inset::xy(8.0, 4.0))
        .group(
            panel_tools(animate)
                .priority(ToolPriority::Pinned)
                .keyed("panels"),
        );
    if animate.dock().shows_time_axis() {
        header = header.group(
            zoom_tools(animate)
                .priority(ToolPriority::Low)
                .keyed("zoom"),
        );
    }
    let Some(tools) = effects_tools else {
        return (header, None);
    };
    for group in tools.leading {
        header = header.group(group);
    }
    header = header.spacer();
    for group in tools.trailing {
        header = header.group(group);
    }
    (header, tools.popup)
}

fn panel_tools(animate: &Animate) -> ToolGroup {
    let dock = animate.dock();
    let chosen = TABS.iter().position(|tab| *tab == dock.tab).unwrap_or(0);
    let tabs = segmented(chosen)
        .segments(TABS.map(wording::dock_tab))
        .glyphs(TABS.map(glyph))
        .labelled()
        .control_size(ControlSize::Small)
        .focusless()
        .enabled(!dock.split)
        .on_select(|animate: &mut Animate, index: usize| {
            if let Some(tab) = TABS.get(index) {
                animate.show_dock(*tab);
            }
        });
    tool_group([
        ToolItem::from(tabs),
        Command::SplitDock
            .tool(
                match dock.tab {
                    DockTab::Sound => MaterialSymbol::SPLITSCREEN,
                    DockTab::Timeline | DockTab::Effects => MaterialSymbol::VERTICAL_SPLIT,
                },
                wording::split_dock(dock.tab),
                animate,
            )
            .checked(dock.split)
            .into(),
    ])
}

fn glyph(tab: DockTab) -> MaterialSymbol {
    match tab {
        DockTab::Timeline => MaterialSymbol::VIEW_TIMELINE,
        DockTab::Effects => MaterialSymbol::AUTO_AWESOME,
        DockTab::Sound => MaterialSymbol::GRAPHIC_EQ,
    }
}

fn zoom_tools(animate: &Animate) -> ToolGroup {
    tool_group([
        Command::ZoomOut.tool(
            MaterialSymbol::ZOOM_OUT,
            tr!("animate.command.zoom_out"),
            animate,
        ),
        Command::ZoomIn.tool(
            MaterialSymbol::ZOOM_IN,
            tr!("animate.command.zoom_in"),
            animate,
        ),
        Command::ZoomToFit.tool(
            MaterialSymbol::FIT_WIDTH,
            tr!("animate.command.zoom_to_fit"),
            animate,
        ),
    ])
}

fn halves(axis: Axis, ratio: &Ratio, first: impl View, second: impl View) -> Element {
    let resized = ratio.clone();
    split(axis, ratio.first(), first, second)
        .on_resize(move |share: f32| {
            resized.set(share);
            skip_view();
        })
        .fill()
        .any()
}

pub(crate) fn sound_desk(animate: &Animate) -> animate_sound_editor::Desk<'_> {
    animate_sound_editor::Desk::new(animate, animate_sound_editor::Reach::new(sound_editing))
}

pub(crate) fn shader_desk(animate: &Animate) -> animate_shader_editor::Desk<'_> {
    animate_shader_editor::Desk::new(animate, animate_shader_editor::Reach::new(workshop))
}

fn sound(animate: &Animate) -> impl View {
    animate_sound_editor::sound_editor(sound_desk(animate))
}

fn effects(animate: &Animate) -> impl View {
    animate_shader_editor::node_editor(shader_desk(animate))
}

fn timeline(animate: &Animate) -> impl View {
    column! {
            Element::new(Dope::new(
                animate.timeline(),
                animate.transport(),
                Names::new(),
                |animate: &mut Animate, by: i64| animate.shift_keys(by),
                |animate: &mut Animate, pour: Pour| animate.retime_pour(pour),
                |animate: &mut Animate, span: HoldSpan| animate.retime_chosen_hold(span),
            ))
            .grow(1.0);
            playhead(animate.timeline(), animate.transport())
                .build()
                .position(0.0, 0.0)
                .fill();
    }
    .fill()
}
