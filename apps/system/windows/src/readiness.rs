use rikka_app::prelude::*;
use rikka_nix::{Modules, PendingRequest, Progress, Rebuild, Stage};
use rikka_widgets::{column, row};
use windows_system::{
    Aftermath, Check, Choices, Fixes, Gamescope, Readiness, Reason, Requirement, Severity, Status,
};

use crate::load::Load;
use crate::manager::{Manager, Page};
use crate::services::failed;
use crate::widgets::failure;

#[derive(Debug, Default)]
pub(crate) struct ReadinessState {
    probe: Load<Readiness>,
    gamescope: bool,
    dismissed: bool,
    rebuild: Rebuild,
    preparing: bool,
    aftermath: Option<Aftermath>,
    restart: bool,
    error: Option<String>,
}

pub(crate) enum Summary {
    Checking,
    Ready,
    Issues(usize),
    Unknown,
}

impl ReadinessState {
    fn missing(&self) -> Vec<&Check> {
        self.probe.ready().map_or_else(Vec::new, |readiness| {
            readiness
                .checks()
                .iter()
                .filter(|check| {
                    check.requirement.severity() != Severity::Optional
                        && matches!(check.status, Status::Missing(_))
                })
                .collect()
        })
    }

    fn gamescope_missing(&self) -> bool {
        self.probe.ready().is_some_and(|readiness| {
            readiness.reason(Requirement::Gamescope).is_some()
                || readiness.reason(Requirement::GamescopeNice).is_some()
        })
    }

    fn is_busy(&self) -> bool {
        self.preparing || self.rebuild.is_running()
    }

    pub(crate) fn summary(&self) -> Summary {
        match &self.probe {
            Load::Loading => Summary::Checking,
            Load::Failed(_) => Summary::Unknown,
            Load::Ready(_) => match self.missing().len() {
                0 => Summary::Ready,
                count => Summary::Issues(count),
            },
        }
    }
}

impl Manager {
    pub(crate) fn probe_readiness(&mut self) {
        self.readiness.probe = Load::Loading;
        spawn_blocking(
            Readiness::system,
            |manager: &mut Manager, readiness: Readiness| {
                motion::reshape();
                manager.readiness.probe = Load::Ready(readiness);
            },
        );
    }

    pub(crate) fn show_readiness(&mut self) {
        motion::reshape();
        self.readiness.dismissed = false;
        self.go(Page::Library);
    }

    fn dismiss_readiness(&mut self) {
        motion::reshape();
        self.readiness.dismissed = true;
    }

    fn choose_gamescope(&mut self, on: bool) {
        self.readiness.gamescope = on;
    }

    fn dismiss_restart(&mut self) {
        motion::reshape();
        self.readiness.restart = false;
    }

    fn fix_system(&mut self) {
        if self.readiness.is_busy() {
            return;
        }
        let Some(readiness) = self.readiness.probe.ready().cloned() else {
            return;
        };
        let choices = Choices {
            gamescope: match self.readiness.gamescope {
                true => Gamescope::Enable,
                false => Gamescope::Leave,
            },
        };
        self.readiness.preparing = true;
        self.readiness.error = None;
        self.readiness.rebuild.dismiss_refusal();
        spawn_blocking(
            move || {
                let modules = Modules::system().map_err(failed)?;
                Fixes::plan(&readiness, &modules, choices).map_err(failed)
            },
            |manager: &mut Manager, planned: Result<Option<Fixes>, String>| {
                manager.readiness.preparing = false;
                match planned {
                    Ok(Some(fixes)) => manager.apply_fixes(&fixes),
                    Ok(None) => {
                        manager.readiness.error =
                            Some(tr!("windows.readiness.nothing").to_string());
                    }
                    Err(error) => manager.readiness.error = Some(error),
                }
            },
        );
    }

    fn apply_fixes(&mut self, fixes: &Fixes) {
        self.readiness.aftermath = Some(fixes.aftermath());
        let pending: PendingRequest = self.readiness.rebuild.start(fixes.request());
        let sender = self.sender.clone();
        spawn_blocking(
            move || {
                pending.send(move |progress| {
                    if sender
                        .send(move |manager: &mut Manager| manager.rebuild_progressed(progress))
                        .is_err()
                    {
                        tracing::debug!("rebuild progress after the window closed");
                    }
                })
            },
            |manager: &mut Manager, sent: rikka_nix::Result<()>| {
                if let Err(error) = sent {
                    manager.readiness.rebuild.fail(&error);
                }
            },
        );
    }

    fn rebuild_progressed(&mut self, progress: Progress) {
        let Some(outcome) = self.readiness.rebuild.handle_progress(progress) else {
            return;
        };
        motion::reshape();
        if matches!(outcome, rikka_nix::Outcome::Done { .. }) {
            self.readiness.restart = self.readiness.aftermath == Some(Aftermath::Reboot);
        }
        self.probe_readiness();
    }

    fn dismiss_refusal(&mut self) {
        self.readiness.rebuild.dismiss_refusal();
    }
}

pub(crate) fn requirement_name(requirement: Requirement) -> Label {
    match requirement {
        Requirement::UserNamespaces => tr!("windows.readiness.requirement.user-namespaces"),
        Requirement::VulkanDrivers => tr!("windows.readiness.requirement.vulkan-drivers"),
        Requirement::Graphics32 => tr!("windows.readiness.requirement.graphics-32bit"),
        Requirement::Kernel => tr!("windows.readiness.requirement.kernel"),
        Requirement::Ntsync => tr!("windows.readiness.requirement.ntsync"),
        Requirement::Gamescope => tr!("windows.readiness.requirement.gamescope"),
        Requirement::GamescopeNice => tr!("windows.readiness.requirement.gamescope-nice"),
    }
}

pub(crate) fn reason_text(reason: &Reason) -> Label {
    match reason {
        Reason::KernelTooOld { release } => {
            tr!(
                "windows.readiness.reason.kernel-too-old",
                release = release.as_str()
            )
        }
        Reason::NtsyncUnsupported => tr!("windows.readiness.reason.ntsync-unsupported"),
        Reason::NtsyncNotLoaded => tr!("windows.readiness.reason.ntsync-not-loaded"),
        Reason::NtsyncDenied => tr!("windows.readiness.reason.ntsync-denied"),
        Reason::GraphicsDriversMissing => tr!("windows.readiness.reason.graphics-drivers-missing"),
        Reason::VulkanDriversMissing => tr!("windows.readiness.reason.vulkan-drivers-missing"),
        Reason::Graphics32Missing => tr!("windows.readiness.reason.graphics-32-missing"),
        Reason::UserNamespacesUnsupported => {
            tr!("windows.readiness.reason.user-namespaces-unsupported")
        }
        Reason::UserNamespacesDisabled => tr!("windows.readiness.reason.user-namespaces-disabled"),
        Reason::UnprivilegedClonesDisabled => {
            tr!("windows.readiness.reason.unprivileged-clones-disabled")
        }
        Reason::AppArmorRestricted => tr!("windows.readiness.reason.apparmor-restricted"),
        Reason::GamescopeMissing => tr!("windows.readiness.reason.gamescope-missing"),
        Reason::NoCapSysNice => tr!("windows.readiness.reason.no-cap-sys-nice"),
    }
}

fn item(check: &Check) -> Element {
    let Status::Missing(reason) = &check.status else {
        return Element::empty();
    };
    let (symbol, tint) = match check.requirement.severity() {
        Severity::Required => (MaterialSymbol::ERROR, palette().danger),
        Severity::Recommended | Severity::Optional => (MaterialSymbol::WARNING, palette().warning),
    };
    row! {
        icon(symbol).extent(Length::px(16.0)).color(tint);
        column! {
            text(requirement_name(check.requirement)).label().medium();
            text(reason_text(reason)).caption().muted().fill_width();
            if !reason.is_fixable() {
                text(tr!("windows.readiness.manual")).caption().muted().fill_width();
            }
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .min_width(0.0);
    }
    .gap(Space::SNUG)
    .align_items(Align::Start)
    .fill_width()
    .any()
}

fn working(stage: Stage, preparing: bool) -> Element {
    let label = match (preparing, stage) {
        (true, _) => tr!("windows.readiness.planning"),
        (false, Stage::Requested) => tr!("windows.readiness.authorising"),
        (false, Stage::Idle | Stage::Running) => tr!("windows.readiness.applying"),
    };
    row! {
        spinner().extent(Length::px(14.0));
        text(label).caption().no_wrap();
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .any()
}

pub(crate) fn strip(manager: &Manager) -> Collapsible {
    let state = &manager.readiness;
    let missing = state.missing();
    let restart = state.restart.then(|| {
        motion::unfold(
            "restart",
            banner(tr!("windows.readiness.restart"))
                .symbol(MaterialSymbol::RESTART_ALT)
                .tint(palette().warning)
                .on_dismiss(tr!("windows.action.dismiss"), Manager::dismiss_restart),
        )
    });
    let shown = (!state.dismissed && (!missing.is_empty() || state.is_busy())) || restart.is_some();
    let content = shown.then(|| {
        let fixable = missing.iter().any(|check| {
            check.status.reason().is_some_and(Reason::is_fixable)
        }) || (state.gamescope && state.gamescope_missing());
        let refusal = state.rebuild.refusal().map(ToString::to_string);
        let panel = (!state.dismissed && !missing.is_empty()).then(|| {
            motion::unfold(
                "readiness",
                container(
                    column! {
                        row! {
                            icon(MaterialSymbol::HEALTH_AND_SAFETY).extent(Length::px(20.0)).color(palette().warning);
                            text(tr!("windows.readiness.title")).label().semibold().grow(1.0);
                            button(text(tr!("windows.action.dismiss")))
                                .ghost()
                                .small()
                                .on_press(Manager::dismiss_readiness);
                        }
                        .gap(Space::SNUG)
                        .align_items(Align::Center)
                        .fill_width();
                        column_of(missing.iter().map(|check| item(check)))
                            .gap(Space::SNUG)
                            .fill_width();
                        if state.gamescope_missing() {
                            checkbox(state.gamescope)
                                .label(tr!("windows.readiness.gamescope-choice"))
                                .enabled(!state.is_busy())
                                .on_toggle(Manager::choose_gamescope);
                        }
                        row! {
                            match state.is_busy() {
                                true => motion::swap("working", working(state.rebuild.stage(), state.preparing)),
                                false => motion::swap("idle", text(tr!("windows.readiness.prompt")).caption().muted()),
                            };
                            spacer().grow(1.0);
                            button(text(tr!("windows.readiness.fix")))
                                .primary()
                                .enabled(fixable && !state.is_busy())
                                .on_press(Manager::fix_system);
                        }
                        .gap(Space::SNUG)
                        .align_items(Align::Center)
                        .fill_width();
                        failure("readiness-error", state.error.as_deref());
                        failure("readiness-refusal", refusal.as_deref());
                        if refusal.is_some() {
                            button(text(tr!("windows.action.dismiss")))
                                .ghost()
                                .small()
                                .on_press(Manager::dismiss_refusal);
                        }
                    }
                    .gap(Space::NORMAL)
                    .fill_width(),
                )
                .surface()
                .radius(Corner::Panel)
                .border(1.0, palette().outline)
                .padding(Space::ROOMY)
                .fill_width(),
            )
        });
        container(
            column! {
                restart;
                panel;
            }
            .gap(Space::SNUG)
            .fill_width(),
        )
        .padding(Inset::edges(Space::ROOMY, Space::WIDE, Space::NONE, Space::WIDE))
        .fill_width()
    });
    collapsible(content).fill_width()
}
