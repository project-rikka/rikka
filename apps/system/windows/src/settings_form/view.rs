use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use windows_launch::{Feature, Support};
use windows_settings::{
    DisplayDriver, Gamescope, LaunchSettings, MangoHud, OverlayDetail, OverlayPosition, Resolution,
    RunnerChoice, ScaleFilter, WindowMode,
};

use super::{Context, SettingsForm, SettingsTarget};
use crate::manager::Manager;
use crate::protonfixes::{self, Site};
use crate::services::pick_runner;
use crate::widgets::{failure, icon_button, labelled, unsupported};

const NUMBER: f32 = 112.0;
const PICKER: f32 = 240.0;
const VARIABLE: f32 = 220.0;
const DEFAULT_OUTPUT: (u32, u32) = (1920, 1080);
const DEFAULT_FRAME_LIMIT: u32 = 60;
const MAX_EDGE: f32 = 16384.0;
const MAX_FRAME_LIMIT: f32 = 1000.0;
const SOFTEST: f32 = 20.0;

const DRIVERS: [DisplayDriver; 2] = [DisplayDriver::Wayland, DisplayDriver::X11];
const FILTERS: [ScaleFilter; 5] = [
    ScaleFilter::Linear,
    ScaleFilter::Nearest,
    ScaleFilter::Fsr,
    ScaleFilter::Nis,
    ScaleFilter::Pixel,
];
const MODES: [WindowMode; 3] = [
    WindowMode::Windowed,
    WindowMode::Borderless,
    WindowMode::Fullscreen,
];
const DETAILS: [OverlayDetail; 4] = [
    OverlayDetail::FrameRate,
    OverlayDetail::Basic,
    OverlayDetail::Detailed,
    OverlayDetail::Full,
];
const POSITIONS: [OverlayPosition; 4] = [
    OverlayPosition::TopLeft,
    OverlayPosition::TopRight,
    OverlayPosition::BottomLeft,
    OverlayPosition::BottomRight,
];

fn gated(control: impl View, support: Option<&Support>) -> Element {
    match support.and_then(unsupported) {
        Some(reason) => control.tooltip(reason),
        None => control.any(),
    }
}

fn gated_switch(
    label: Label,
    on: bool,
    support: Option<&Support>,
    target: &SettingsTarget,
    edit: fn(&mut LaunchSettings, bool),
) -> Element {
    let allowed = support.is_none_or(|support| *support == Support::Available);
    let target = target.clone();
    field(
        label,
        gated(
            switch(on)
                .enabled(allowed)
                .on_toggle(move |manager: &mut Manager, on: bool| {
                    manager.change_settings(target.clone(), move |settings| edit(settings, on));
                }),
            support,
        ),
    )
    .dimmed(!allowed)
    .any()
}

fn driver_label(driver: DisplayDriver) -> Label {
    match driver {
        DisplayDriver::Wayland => tr!("windows.settings.wayland"),
        DisplayDriver::X11 => tr!("windows.settings.x11"),
    }
}

fn filter_label(filter: ScaleFilter) -> Label {
    match filter {
        ScaleFilter::Linear => tr!("windows.settings.filter-linear"),
        ScaleFilter::Nearest => tr!("windows.settings.filter-nearest"),
        ScaleFilter::Fsr => tr!("windows.settings.filter-fsr"),
        ScaleFilter::Nis => tr!("windows.settings.filter-nis"),
        ScaleFilter::Pixel => tr!("windows.settings.filter-pixel"),
    }
}

fn mode_label(mode: WindowMode) -> Label {
    match mode {
        WindowMode::Windowed => tr!("windows.settings.windowed"),
        WindowMode::Borderless => tr!("windows.settings.borderless"),
        WindowMode::Fullscreen => tr!("windows.settings.fullscreen"),
    }
}

fn detail_label(detail: OverlayDetail) -> Label {
    match detail {
        OverlayDetail::FrameRate => tr!("windows.settings.overlay-frame-rate"),
        OverlayDetail::Basic => tr!("windows.settings.overlay-basic"),
        OverlayDetail::Detailed => tr!("windows.settings.overlay-detailed"),
        OverlayDetail::Full => tr!("windows.settings.overlay-full"),
    }
}

fn position_label(position: OverlayPosition) -> Label {
    match position {
        OverlayPosition::TopLeft => tr!("windows.settings.top-left"),
        OverlayPosition::TopRight => tr!("windows.settings.top-right"),
        OverlayPosition::BottomLeft => tr!("windows.settings.bottom-left"),
        OverlayPosition::BottomRight => tr!("windows.settings.bottom-right"),
    }
}

fn runner_section(context: &Context<'_>, target: &SettingsTarget) -> Element {
    let resolved = match target {
        SettingsTarget::App(_) => pick_runner(
            &RunnerChoice::Default,
            context.default_runner,
            context.runners,
        ),
        SettingsTarget::Preferences => pick_runner(
            &RunnerChoice::Default,
            &RunnerChoice::Default,
            context.runners,
        ),
    };
    let default_label = match resolved {
        Ok(runner) => tr!(
            "windows.settings.runner-default",
            runner = runner.display_name.as_str()
        ),
        Err(_) => tr!("windows.settings.runner-default-none"),
    };
    let mut options = vec![default_label];
    options.extend(
        context
            .runners
            .iter()
            .map(|runner| Label::from(runner.display_name.clone())),
    );
    let selected = match &context.settings.runner {
        RunnerChoice::Default => Some(0),
        RunnerChoice::Named(name) => context
            .runners
            .iter()
            .position(|runner| &runner.name == name)
            .map(|at| at + 1),
    };
    let names: Vec<String> = context
        .runners
        .iter()
        .map(|runner| runner.name.clone())
        .collect();
    let chosen_target = target.clone();
    let missing = match (&context.settings.runner, selected) {
        (RunnerChoice::Named(name), None) => {
            Some(tr!("windows.error.runner-missing", runner = name.as_str()).to_string())
        }
        _ => None,
    };
    section(
        tr!("windows.settings.runner"),
        column! {
            field(
                tr!("windows.settings.runner-choice"),
                combo(selected)
                    .options(options)
                    .on_select(move |manager: &mut Manager, at: usize| {
                        let choice = match at {
                            0 => RunnerChoice::Default,
                            at => names.get(at - 1).cloned().map_or(RunnerChoice::Default, RunnerChoice::Named),
                        };
                        manager.change_settings(chosen_target.clone(), move |settings| settings.runner = choice);
                    })
                    .width(Length::px(PICKER)),
            );
            failure("runner-missing", missing.as_deref());
        }
        .fill_width(),
    )
    .any()
}

fn display_section(context: &Context<'_>, target: &SettingsTarget) -> Element {
    let settings = context.settings;
    let wayland = context.support(Feature::WaylandDriver);
    let wayland_allowed = context.allows(Feature::WaylandDriver);
    let driver_target = target.clone();
    section(
        tr!("windows.settings.display"),
        column! {
            field(
                tr!("windows.settings.driver"),
                gated(
                    segmented(DRIVERS.iter().position(|driver| *driver == settings.display.driver).unwrap_or_default())
                        .segments(DRIVERS.map(driver_label))
                        .enabled(wayland_allowed || settings.display.driver == DisplayDriver::Wayland)
                        .on_select(move |manager: &mut Manager, at: usize| {
                            let driver = DRIVERS.get(at).copied().unwrap_or_default();
                            manager.change_settings(driver_target.clone(), move |settings| settings.display.driver = driver);
                        })
                        .width(Length::px(PICKER)),
                    wayland,
                ),
            );
            gated_switch(
                tr!("windows.settings.hdr"),
                settings.display.hdr,
                context.support(Feature::Hdr),
                target,
                |settings, on| settings.display.hdr = on,
            );
        }
        .gap(Space::NORMAL)
        .fill_width(),
    )
    .any()
}

fn resolution_editor(
    label: Label,
    value: Option<Resolution>,
    render: bool,
    target: &SettingsTarget,
) -> Element {
    let toggle_target = target.clone();
    let width_target = target.clone();
    let height_target = target.clone();
    let editor = value.map(|resolution| {
        row! {
            number_field(resolution.width() as f32)
                .range(1.0..=MAX_EDGE)
                .unit("px")
                .on_commit(move |manager: &mut Manager, width: f32| {
                    manager.set_resolution(width_target.clone(), render, width.round() as u32, resolution.height());
                })
                .width(Length::px(NUMBER));
            text("×").label().muted();
            number_field(resolution.height() as f32)
                .range(1.0..=MAX_EDGE)
                .unit("px")
                .on_commit(move |manager: &mut Manager, height: f32| {
                    manager.set_resolution(height_target.clone(), render, resolution.width(), height.round() as u32);
                })
                .width(Length::px(NUMBER));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .any()
    });
    column! {
        field(
            label,
            switch(value.is_some()).on_toggle(move |manager: &mut Manager, on: bool| {
                manager.change_gamescope(toggle_target.clone(), move |gamescope| {
                    let resolution = on.then(|| {
                        Resolution::new(DEFAULT_OUTPUT.0, DEFAULT_OUTPUT.1).expect("the default resolution is valid")
                    });
                    match render {
                        true => gamescope.render = resolution,
                        false => gamescope.output = resolution,
                    }
                });
            }),
        );
        collapsible(editor.map(|editor| container(editor).align_x(Align::End).fill_width())).lead(Space::SNUG).fill_width();
    }
    .fill_width()
    .any()
}

fn gamescope_details(gamescope: Gamescope, target: &SettingsTarget) -> Element {
    let filter_target = target.clone();
    let sharp_target = target.clone();
    let limit_target = target.clone();
    let limit_value_target = target.clone();
    let mode_target = target.clone();
    let sync_target = target.clone();
    let sharpened = matches!(gamescope.filter, ScaleFilter::Fsr | ScaleFilter::Nis);
    let sharpness = sharpened.then(|| {
        field(
            tr!("windows.settings.sharpness"),
            slider(gamescope.sharpness.value() as f32)
                .range(0.0..=SOFTEST)
                .step(1.0)
                .on_commit(move |manager: &mut Manager, value: f32| {
                    manager.set_sharpness(sharp_target.clone(), value)
                })
                .width(Length::px(PICKER)),
        )
    });
    let limit = gamescope.frame_limit.map(|limit| {
        container(
            number_field(limit as f32)
                .range(1.0..=MAX_FRAME_LIMIT)
                .unit("fps")
                .on_commit(move |manager: &mut Manager, value: f32| {
                    let limit = value.round() as u32;
                    manager.change_gamescope(limit_value_target.clone(), move |gamescope| {
                        gamescope.frame_limit = Some(limit)
                    });
                })
                .width(Length::px(NUMBER)),
        )
        .align_x(Align::End)
        .fill_width()
    });
    column! {
        resolution_editor(tr!("windows.settings.output"), gamescope.output, false, target);
        resolution_editor(tr!("windows.settings.render"), gamescope.render, true, target);
        field(
            tr!("windows.settings.filter"),
            combo(FILTERS.iter().position(|filter| *filter == gamescope.filter))
                .options(FILTERS.map(filter_label))
                .on_select(move |manager: &mut Manager, at: usize| {
                    let filter = FILTERS.get(at).copied().unwrap_or_default();
                    manager.change_gamescope(filter_target.clone(), move |gamescope| gamescope.filter = filter);
                })
                .width(Length::px(PICKER)),
        );
        collapsible(sharpness).lead(Space::NORMAL).fill_width();
        field(
            tr!("windows.settings.frame-limit"),
            switch(gamescope.frame_limit.is_some()).on_toggle(move |manager: &mut Manager, on: bool| {
                manager.change_gamescope(limit_target.clone(), move |gamescope| {
                    gamescope.frame_limit = on.then_some(DEFAULT_FRAME_LIMIT);
                });
            }),
        );
        collapsible(limit).lead(Space::SNUG).fill_width();
        field(
            tr!("windows.settings.window-mode"),
            segmented(MODES.iter().position(|mode| *mode == gamescope.mode).unwrap_or_default())
                .segments(MODES.map(mode_label))
                .on_select(move |manager: &mut Manager, at: usize| {
                    let mode = MODES.get(at).copied().unwrap_or_default();
                    manager.change_gamescope(mode_target.clone(), move |gamescope| gamescope.mode = mode);
                })
                .width(Length::px(PICKER + 80.0)),
        );
        field(
            tr!("windows.settings.adaptive-sync"),
            switch(gamescope.adaptive_sync).on_toggle(move |manager: &mut Manager, on: bool| {
                manager.change_gamescope(sync_target.clone(), move |gamescope| gamescope.adaptive_sync = on);
            }),
        );
    }
    .gap(Space::NORMAL)
    .fill_width()
    .any()
}

fn gamescope_section(context: &Context<'_>, target: &SettingsTarget) -> Element {
    let gamescope = context.settings.gamescope;
    section(
        tr!("windows.settings.gamescope"),
        column! {
            gated_switch(
                tr!("windows.settings.gamescope-enable"),
                gamescope.is_some(),
                context.support(Feature::Gamescope),
                target,
                |settings, on| settings.gamescope = on.then(Gamescope::default),
            );
            collapsible(gamescope.map(|gamescope| gamescope_details(gamescope, target))).lead(Space::NORMAL).fill_width();
        }
        .fill_width(),
    )
    .any()
}

fn overlay_section(context: &Context<'_>, target: &SettingsTarget) -> Element {
    let overlay = context.settings.mangohud;
    let toggle_target = target.clone();
    let details = overlay.map(|overlay| {
        let detail_target = target.clone();
        let position_target = target.clone();
        column! {
            field(
                tr!("windows.settings.overlay-detail"),
                combo(DETAILS.iter().position(|detail| *detail == overlay.detail))
                    .options(DETAILS.map(detail_label))
                    .on_select(move |manager: &mut Manager, at: usize| {
                        let detail = DETAILS.get(at).copied().unwrap_or_default();
                        manager.change_overlay(detail_target.clone(), move |overlay| overlay.detail = detail);
                    })
                    .width(Length::px(PICKER)),
            );
            field(
                tr!("windows.settings.overlay-position"),
                combo(POSITIONS.iter().position(|position| *position == overlay.position))
                    .options(POSITIONS.map(position_label))
                    .on_select(move |manager: &mut Manager, at: usize| {
                        let position = POSITIONS.get(at).copied().unwrap_or_default();
                        manager.change_overlay(position_target.clone(), move |overlay| overlay.position = position);
                    })
                    .width(Length::px(PICKER)),
            );
        }
        .gap(Space::NORMAL)
        .fill_width()
    });
    section(
        tr!("windows.settings.overlay"),
        column! {
            field(
                tr!("windows.settings.mangohud"),
                switch(overlay.is_some()).on_toggle(move |manager: &mut Manager, on: bool| {
                    manager.change_settings(toggle_target.clone(), move |settings| {
                        settings.mangohud = on.then(MangoHud::default);
                    });
                }),
            );
            collapsible(details).lead(Space::NORMAL).fill_width();
        }
        .fill_width(),
    )
    .any()
}

fn upscaling_section(context: &Context<'_>, target: &SettingsTarget) -> Element {
    let upscaling = context.settings.upscaling;
    section(
        tr!("windows.settings.upscaling"),
        column! {
            gated_switch(tr!("windows.settings.dlss"), upscaling.dlss_upgrade, context.support(Feature::DlssUpgrade), target, |settings, on| settings.upscaling.dlss_upgrade = on);
            gated_switch(tr!("windows.settings.fsr4"), upscaling.fsr4_upgrade, context.support(Feature::Fsr4Upgrade), target, |settings, on| settings.upscaling.fsr4_upgrade = on);
            gated_switch(tr!("windows.settings.xess"), upscaling.xess_upgrade, context.support(Feature::XessUpgrade), target, |settings, on| settings.upscaling.xess_upgrade = on);
            gated_switch(tr!("windows.settings.nvapi"), upscaling.nvapi, context.support(Feature::Nvapi), target, |settings, on| settings.upscaling.nvapi = on);
        }
        .gap(Space::NORMAL)
        .fill_width(),
    )
    .any()
}

fn shaders_section(context: &Context<'_>, target: &SettingsTarget) -> Element {
    section(
        tr!("windows.settings.shaders"),
        gated_switch(
            tr!("windows.settings.shader-async"),
            context.settings.shader_async,
            context.support(Feature::ShaderAsync),
            target,
            |settings, on| settings.shader_async = on,
        ),
    )
    .any()
}

fn environment_editor(form: &SettingsForm, target: &SettingsTarget) -> Element {
    let rows: Vec<Element> = form
        .environment
        .iter()
        .enumerate()
        .map(|(at, variable)| {
            let name_target = target.clone();
            let name_submit = target.clone();
            let value_target = target.clone();
            let value_submit = target.clone();
            let removed = target.clone();
            row! {
                text_field(&variable.name)
                    .placeholder(tr!("windows.settings.variable-name"))
                    .on_change(|| {})
                    .on_blur(move |manager: &mut Manager| manager.commit_environment(name_target.clone()))
                    .on_submit(move |manager: &mut Manager| manager.commit_environment(name_submit.clone()))
                    .width(Length::px(VARIABLE));
                text("=").label().muted();
                text_field(&variable.value)
                    .placeholder(tr!("windows.settings.variable-value"))
                    .on_change(|| {})
                    .on_blur(move |manager: &mut Manager| manager.commit_environment(value_target.clone()))
                    .on_submit(move |manager: &mut Manager| manager.commit_environment(value_submit.clone()))
                    .grow(1.0);
                icon_button(MaterialSymbol::CLOSE, tr!("windows.action.remove"), move |manager: &mut Manager| {
                    manager.remove_variable(removed.clone(), at);
                });
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width()
            .build()
            .keyed(("variable", at))
        })
        .collect();
    let added = target.clone();
    column! {
        text(tr!("windows.settings.environment")).label();
        column_of(rows).gap(Space::SNUG).fill_width();
        button(labelled(MaterialSymbol::ADD, tr!("windows.settings.add-variable")))
            .ghost()
            .small()
            .on_press(move |manager: &mut Manager| manager.add_variable(added.clone()))
            .align_self(Align::Start);
    }
    .gap(Space::SNUG)
    .fill_width()
    .any()
}

fn compatibility_section(
    context: &Context<'_>,
    form: &SettingsForm,
    target: &SettingsTarget,
) -> Element {
    let app_fields = match target {
        SettingsTarget::App(id) => {
            let arguments_blur = id.clone();
            let arguments_submit = id.clone();
            let directory_blur = id.clone();
            let directory_submit = id.clone();
            Some(column! {
                text(tr!("windows.settings.protonfixes")).label();
                gated(
                    protonfixes::picker(
                        Site::Details,
                        &form.protonfixes,
                        context.settings.protonfixes.as_deref(),
                        context.umu_failure,
                        context.allows(Feature::Protonfixes),
                    ),
                    context.support(Feature::Protonfixes),
                );
                text(tr!("windows.settings.arguments")).label();
                text_field(&form.arguments)
                    .placeholder(tr!("windows.settings.arguments-placeholder"))
                    .on_change(|| {})
                    .on_blur(move |manager: &mut Manager| manager.commit_arguments(arguments_blur.clone()))
                    .on_submit(move |manager: &mut Manager| manager.commit_arguments(arguments_submit.clone()))
                    .fill_width();
                text(tr!("windows.settings.working-directory")).label();
                text_field(&form.working_directory)
                    .placeholder(tr!("windows.settings.working-directory-placeholder"))
                    .on_change(|| {})
                    .on_blur(move |manager: &mut Manager| manager.commit_working_directory(directory_blur.clone()))
                    .on_submit(move |manager: &mut Manager| manager.commit_working_directory(directory_submit.clone()))
                    .fill_width();
            }
            .gap(Space::SNUG)
            .fill_width())
        }
        SettingsTarget::Preferences => None,
    };
    section(
        tr!("windows.settings.compatibility"),
        column! {
            app_fields;
            environment_editor(form, target);
        }
        .gap(Space::ROOMY)
        .fill_width(),
    )
    .any()
}

pub(crate) fn editor(context: &Context<'_>, form: &SettingsForm) -> Element {
    let target = &form.target;
    column! {
        failure(("settings-error", target.clone()), form.error.as_deref());
        runner_section(context, target);
        display_section(context, target);
        gamescope_section(context, target);
        overlay_section(context, target);
        upscaling_section(context, target);
        shaders_section(context, target);
        compatibility_section(context, form, target);
    }
    .gap(Space::NORMAL)
    .fill_width()
    .any()
}
