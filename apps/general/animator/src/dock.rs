use animator_fluid::Pour;
use animator_shader_editor::HeaderTools;
use animator_sheet::HoldSpan;
use animator_timeline::{Dope, Names, playhead};
use rikka_app::prelude::*;
use rikka_widgets::column;

use crate::animator::{Animator, DockLayout, DockTab, sound_editing, workshop};
use crate::bar;
use crate::command::Command;
use crate::wording;

const TABS: [DockTab; 3] = [DockTab::Timeline, DockTab::Nodes, DockTab::Sound];

pub(crate) fn dock(animator: &Animator) -> impl View {
    let dock = animator.dock();
    let layout = dock.layout();
    let node_tools = dock
        .shows_nodes()
        .then(|| animator_shader_editor::header_tools(shader_desk(animator)));
    let content = match layout {
        DockLayout::TimelineBesideNodes => halves(
            Axis::Horizontal,
            &dock.ratio,
            timeline(animator),
            nodes(animator),
        ),
        DockLayout::TimelineOverSound => halves(
            Axis::Vertical,
            &dock.stack,
            timeline(animator),
            sound(animator),
        ),
        DockLayout::Tab(DockTab::Timeline) => timeline(animator).any(),
        DockLayout::Tab(DockTab::Nodes) => nodes(animator).any(),
        DockLayout::Tab(DockTab::Sound) => sound(animator).any(),
    };
    let (header, popup) = header(animator, node_tools);
    let mut parts = vec![bar::bar(animator).any(), rule().any(), header.any()];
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

fn header(animator: &Animator, node_tools: Option<HeaderTools>) -> (Toolbar, Option<Element>) {
    let mut header = toolbar()
        .divided()
        .gap(Space::TIGHT)
        .padding(Inset::xy(8.0, 4.0))
        .group(
            panel_tools(animator)
                .priority(ToolPriority::Pinned)
                .keyed("panels"),
        );
    if animator.dock().shows_time_axis() {
        header = header.group(
            zoom_tools(animator)
                .priority(ToolPriority::Low)
                .keyed("zoom"),
        );
    }
    let Some(tools) = node_tools else {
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

fn panel_tools(animator: &Animator) -> ToolGroup {
    let dock = animator.dock();
    let chosen = TABS.iter().position(|tab| *tab == dock.tab).unwrap_or(0);
    let tabs = segmented(chosen)
        .segments(TABS.map(wording::dock_tab))
        .glyphs(TABS.map(glyph))
        .labelled()
        .control_size(ControlSize::Small)
        .focusless()
        .enabled(!dock.split)
        .on_select(|animator: &mut Animator, index: usize| {
            if let Some(tab) = TABS.get(index) {
                animator.show_dock(*tab);
            }
        });
    tool_group([
        ToolItem::from(tabs),
        Command::SplitDock
            .tool(
                match dock.tab {
                    DockTab::Sound => MaterialSymbol::SPLITSCREEN,
                    DockTab::Timeline | DockTab::Nodes => MaterialSymbol::VERTICAL_SPLIT,
                },
                wording::split_dock(dock.tab),
                animator,
            )
            .checked(dock.split)
            .into(),
    ])
}

fn glyph(tab: DockTab) -> MaterialSymbol {
    match tab {
        DockTab::Timeline => MaterialSymbol::VIEW_TIMELINE,
        DockTab::Nodes => MaterialSymbol::SCHEMA,
        DockTab::Sound => MaterialSymbol::GRAPHIC_EQ,
    }
}

fn zoom_tools(animator: &Animator) -> ToolGroup {
    tool_group([
        Command::ZoomOut.tool(
            MaterialSymbol::ZOOM_OUT,
            tr!("animator.command.zoom_out"),
            animator,
        ),
        Command::ZoomIn.tool(
            MaterialSymbol::ZOOM_IN,
            tr!("animator.command.zoom_in"),
            animator,
        ),
        Command::ZoomToFit.tool(
            MaterialSymbol::FIT_WIDTH,
            tr!("animator.command.zoom_to_fit"),
            animator,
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

pub(crate) fn sound_desk(animator: &Animator) -> animator_sound_editor::Desk<'_> {
    animator_sound_editor::Desk::new(animator, animator_sound_editor::Reach::new(sound_editing))
}

pub(crate) fn shader_desk(animator: &Animator) -> animator_shader_editor::Desk<'_> {
    animator_shader_editor::Desk::new(animator, animator_shader_editor::Reach::new(workshop))
}

fn sound(animator: &Animator) -> impl View {
    animator_sound_editor::sound_editor(sound_desk(animator))
}

fn nodes(animator: &Animator) -> impl View {
    animator_shader_editor::node_editor(shader_desk(animator))
}

pub(crate) fn extra(animator: &Animator) -> Option<Element> {
    match animator.dock().layout() {
        DockLayout::Tab(DockTab::Nodes) | DockLayout::TimelineBesideNodes => {
            let tools = animator_shader_editor::header_tools(shader_desk(animator));
            let mut bar = toolbar()
                .divided()
                .gap(Space::TIGHT)
                .padding(Inset::xy(8.0, 4.0));
            for group in tools.leading {
                bar = bar.group(group);
            }
            bar = bar.spacer();
            for group in tools.trailing {
                bar = bar.group(group);
            }
            let mut parts = vec![bar.any()];
            parts.extend(tools.popup);
            parts.push(rule().any());
            parts.push(container(nodes(animator)).grow(1.0).fill_width().any());
            Some(column_of(parts).fill().any())
        }
        DockLayout::Tab(DockTab::Sound) | DockLayout::TimelineOverSound => {
            Some(sound(animator).any())
        }
        DockLayout::Tab(DockTab::Timeline) => None,
    }
}

pub(crate) fn timeline(animator: &Animator) -> impl View {
    column! {
            Element::new(Dope::new(
                animator.timeline(),
                animator.transport(),
                Names::new(),
                |animator: &mut Animator, by: i64| animator.shift_keys(by),
                |animator: &mut Animator, pour: Pour| animator.retime_pour(pour),
                |animator: &mut Animator, span: HoldSpan| animator.retime_chosen_hold(span),
            ))
            .grow(1.0);
            playhead(animator.timeline(), animator.transport())
                .build()
                .position(0.0, 0.0)
                .fill();
    }
    .fill()
}
