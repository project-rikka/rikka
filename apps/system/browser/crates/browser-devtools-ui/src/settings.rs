use browser_devtools::ColorSchemeSimulation;
use rikka_app::prelude::*;

use crate::dock::Placement;
use crate::toolbox::Toolbox;

const PLACEMENTS: [Placement; 4] = [
    Placement::Bottom,
    Placement::Right,
    Placement::Left,
    Placement::Window,
];
const SCHEMES: [ColorSchemeSimulation; 3] = [
    ColorSchemeSimulation::None,
    ColorSchemeSimulation::Light,
    ColorSchemeSimulation::Dark,
];
const INDENTS: [u32; 3] = [2, 4, 8];

fn switch_field(label: Label, on: bool, change: impl Fn(&mut Toolbox, bool) + 'static) -> Element {
    field(label, switch(on).on_toggle(change)).any()
}

pub(crate) fn view(toolbox: &Toolbox) -> Element {
    let preferences = toolbox.preferences();
    let emulation = toolbox.emulation().clone();
    let placement = toolbox.placement();
    page([
        section(
            tr!("devtools.settings.toolbox"),
            column_of([
                field(
                    tr!("devtools.settings.placement"),
                    combo(
                        PLACEMENTS
                            .iter()
                            .position(|candidate| *candidate == placement),
                    )
                    .options([
                        tr!("devtools.toolbox.dock-bottom"),
                        tr!("devtools.toolbox.dock-right"),
                        tr!("devtools.toolbox.dock-left"),
                        tr!("devtools.toolbox.dock-window"),
                    ])
                    .on_select(|toolbox: &mut Toolbox, index: usize| {
                        if let Some(placement) = PLACEMENTS.get(index) {
                            toolbox.place(*placement);
                        }
                    })
                    .width(200.0),
                )
                .any(),
                switch_field(
                    tr!("devtools.toolbox.split-console"),
                    preferences.split_console,
                    |toolbox: &mut Toolbox, _: bool| toolbox.toggle_split_console(),
                ),
            ])
            .gap(Space::SNUG),
        )
        .any(),
        section(
            tr!("devtools.settings.console"),
            column_of([
                switch_field(
                    tr!("devtools.console.persist"),
                    preferences.persist_logs,
                    |toolbox: &mut Toolbox, on: bool| toolbox.set_persist_logs(on),
                ),
                switch_field(
                    tr!("devtools.console.timestamps"),
                    preferences.timestamps,
                    |toolbox: &mut Toolbox, on: bool| toolbox.set_timestamps(on),
                ),
            ])
            .gap(Space::SNUG),
        )
        .any(),
        section(
            tr!("devtools.settings.editor"),
            field(
                tr!("devtools.settings.indent"),
                segmented(
                    INDENTS
                        .iter()
                        .position(|indent| *indent == preferences.indent)
                        .unwrap_or(0),
                )
                .segments(INDENTS.map(|indent| Label::from(indent.to_string())))
                .on_select(|toolbox: &mut Toolbox, index: usize| {
                    if let Some(indent) = INDENTS.get(index) {
                        toolbox.update_preferences(|preferences| preferences.indent = *indent);
                    }
                }),
            ),
        )
        .any(),
        section(
            tr!("devtools.settings.advanced"),
            column_of([
                switch_field(
                    tr!("devtools.network.disable-cache"),
                    preferences.disable_cache,
                    |toolbox: &mut Toolbox, on: bool| toolbox.set_cache_disabled(on),
                ),
                switch_field(
                    tr!("devtools.toolbox.disable-javascript"),
                    emulation.javascript_disabled,
                    |toolbox: &mut Toolbox, on: bool| {
                        toolbox.emulate(|emulation| emulation.javascript_disabled = on)
                    },
                ),
                switch_field(
                    tr!("devtools.settings.service-workers-http"),
                    emulation.service_workers_over_http,
                    |toolbox: &mut Toolbox, on: bool| {
                        toolbox.emulate(|emulation| emulation.service_workers_over_http = on)
                    },
                ),
                switch_field(
                    tr!("devtools.settings.offline"),
                    emulation.offline,
                    |toolbox: &mut Toolbox, on: bool| {
                        toolbox.emulate(|emulation| emulation.offline = on)
                    },
                ),
                switch_field(
                    tr!("devtools.settings.reduced-motion"),
                    emulation.reduced_motion,
                    |toolbox: &mut Toolbox, on: bool| {
                        toolbox.emulate(|emulation| emulation.reduced_motion = on)
                    },
                ),
                switch_field(
                    tr!("devtools.toolbox.print-media"),
                    emulation.print,
                    |toolbox: &mut Toolbox, on: bool| {
                        toolbox.emulate(|emulation| emulation.print = on)
                    },
                ),
                field(
                    tr!("devtools.toolbox.color-scheme"),
                    segmented(
                        SCHEMES
                            .iter()
                            .position(|scheme| *scheme == emulation.color_scheme)
                            .unwrap_or(0),
                    )
                    .segments([
                        tr!("devtools.toolbox.scheme-none"),
                        tr!("devtools.toolbox.scheme-light"),
                        tr!("devtools.toolbox.scheme-dark"),
                    ])
                    .on_select(|toolbox: &mut Toolbox, index: usize| {
                        if let Some(scheme) = SCHEMES.get(index) {
                            toolbox.emulate(|emulation| emulation.color_scheme = *scheme);
                        }
                    }),
                )
                .any(),
            ])
            .gap(Space::SNUG),
        )
        .any(),
    ])
    .fill()
    .any()
}
