use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use windows_runner::{Release, Runner, Verification};
use windows_runtime::{RuntimeId, Status};
use windows_settings::RunnerChoice;

use super::{FAMILIES, Releases};
use crate::format;
use crate::load::{Load, loading};
use crate::manager::{Confirm, Manager};
use crate::progress::bar;
use crate::widgets::{disk_size, failure, labelled};

const CONTENT: f32 = 900.0;

fn update_for<'a>(manager: &'a Manager, runner: &Runner) -> Option<&'a Release> {
    let identity = runner.identity.as_ref()?;
    let updates = manager.runners_page.updates.as_ref()?.ready()?;
    updates
        .iter()
        .find(|update| update.family == identity.family && update.installed == identity.version)
        .and_then(|update| update.update.as_ref().ok())
        .and_then(Option::as_ref)
}

fn installed_row(manager: &Manager, runner: &Runner) -> Element {
    let named = RunnerChoice::Named(runner.name.clone());
    let is_default = manager.preferences.launch.runner == named;
    let removed = runner.name.clone();
    let update = update_for(manager, runner).cloned();
    let family = runner.identity.as_ref().map_or_else(
        || tr!("windows.runners.unknown-family"),
        |identity| {
            tr!(
                "windows.runners.family-version",
                family = identity.family.name(),
                version = identity.version.to_string().as_str()
            )
        },
    );
    let busy = manager.runners_page.install.is_some();
    motion::unfold(
        ("runner", runner.name.clone()),
        row! {
            icon(MaterialSymbol::DEPLOYED_CODE).extent(Length::px(22.0)).color(palette().accent);
            column! {
                row! {
                    text(runner.display_name.clone()).label().semibold().no_wrap();
                    if is_default {
                        motion::mark("default", badge(tr!("windows.runners.default")).tint(palette().accent));
                    }
                    update.as_ref().map(|release| {
                        motion::mark(("update", release.tag.clone()), badge(tr!("windows.runners.update", version = release.tag.as_str())).tint(palette().warning))
                    });
                }
                .gap(Space::SNUG)
                .align_items(Align::Center);
                row! {
                    text(family).caption().muted().no_wrap();
                    disk_size(&runner.path);
                }
                .gap(Space::NORMAL);
            }
            .gap(Space::HAIR)
            .grow(1.0)
            .min_width(0.0);
            update.map(|release| {
                button(labelled(MaterialSymbol::UPGRADE, tr!("windows.runners.install-update")))
                    .secondary()
                    .small()
                    .enabled(!busy)
                    .on_press(move |manager: &mut Manager| manager.request_install(release.clone()))
            });
            button(text(tr!("windows.runners.make-default")))
                .ghost()
                .small()
                .enabled(!is_default)
                .on_press(move |manager: &mut Manager| manager.set_default_runner(named.clone()));
            button(text(tr!("windows.action.remove")))
                .ghost()
                .small()
                .on_press(move |manager: &mut Manager| manager.ask_remove_runner(removed.clone()));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .padding(Inset::xy(Space::NORMAL, Space::SNUG))
        .fill_width(),
    )
}

fn installed_section(manager: &Manager) -> Element {
    let newest = manager.preferences.launch.runner == RunnerChoice::Default;
    section(
        tr!("windows.runners.installed"),
        column! {
            loading(&manager.runners, |runners| {
                match runners.is_empty() {
                    true => text(tr!("windows.runners.none")).caption().muted().any(),
                    false => column_of(runners.iter().map(|runner| installed_row(manager, runner))).gap(Space::HAIR).fill_width().any(),
                }
            });
            row! {
                text(match newest {
                    true => tr!("windows.runners.default-newest"),
                    false => tr!("windows.runners.default-pinned"),
                })
                .caption()
                .muted()
                .grow(1.0);
                button(text(tr!("windows.runners.use-newest")))
                    .ghost()
                    .small()
                    .enabled(!newest)
                    .on_press(|manager: &mut Manager| manager.set_default_runner(RunnerChoice::Default));
            }
            .align_items(Align::Center)
            .fill_width();
            column_of(manager.runners_page.rejected.iter().map(|rejected| {
                text(tr!("windows.runners.rejected", reason = rejected.as_str())).caption().color(palette().warning).fill_width().any()
            }))
            .fill_width();
        }
        .gap(Space::SNUG)
        .fill_width(),
    )
    .any()
}

fn release_row(manager: &Manager, release: &Release) -> Element {
    let installed = manager.installed_runners().iter().any(|runner| {
        runner.identity.as_ref().is_some_and(|identity| {
            identity.family == release.family && identity.version == release.version
        })
    });
    let job = manager.runners_page.install.as_ref();
    let this = job.is_some_and(|job| job.tag == release.tag);
    let chosen = release.clone();
    let action = match (installed, this) {
        (true, _) => motion::swap(
            "installed",
            badge(tr!("windows.runners.installed-mark"))
                .symbol(MaterialSymbol::CHECK)
                .tint(palette().success),
        ),
        (false, true) => {
            let job = job.expect("the running install is this release");
            motion::swap(
                "installing",
                row! {
                    column! {
                        bar(job.fraction);
                        text(match job.extracting {
                            true => tr!("windows.runners.extracting"),
                            false => tr!("windows.runners.downloading"),
                        })
                        .caption()
                        .muted();
                    }
                    .gap(Space::HAIR)
                    .width(Length::px(180.0));
                    button(text(tr!("windows.action.cancel"))).ghost().small().on_press(Manager::cancel_runner_install);
                }
                .gap(Space::SNUG)
                .align_items(Align::Center),
            )
        }
        (false, false) => motion::swap(
            "install",
            button(labelled(
                MaterialSymbol::DOWNLOAD,
                tr!("windows.runners.install"),
            ))
            .secondary()
            .small()
            .enabled(job.is_none())
            .on_press(move |manager: &mut Manager| manager.request_install(chosen.clone())),
        ),
    };
    row! {
        column! {
            row! {
                text(release.title.clone()).label().no_wrap();
                if release.prerelease {
                    badge(tr!("windows.runners.prerelease")).tint(palette().warning);
                }
                if release.verification == Verification::Unverified {
                    badge(tr!("windows.runners.unverified")).tint(palette().danger);
                }
            }
            .gap(Space::SNUG)
            .align_items(Align::Center);
            text(match release.published {
                Some(published) => tr!("windows.runners.release-meta", date = format::date(published).as_str(), size = format::bytes(release.asset.size).as_str()),
                None => Label::from(format::bytes(release.asset.size)),
            })
            .caption()
            .muted();
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .min_width(0.0);
        action;
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::NORMAL, Space::SNUG))
    .fill_width()
    .build()
    .keyed(("release", release.tag.clone()))
}

fn catalog_section(manager: &Manager) -> Element {
    let family = manager.runners_page.family();
    let releases = manager
        .runners_page
        .releases
        .get(&family)
        .map_or_else(|| loading(&Load::<Releases>::Loading, |_| spacer()), |load| {
            loading(load, |releases| {
                column! {
                    column_of(releases.releases.iter().map(|release| release_row(manager, release))).gap(Space::HAIR).fill_width();
                    releases.next.map(|_| {
                        button(text(tr!("windows.runners.more")))
                            .ghost()
                            .loading(manager.runners_page.loading_more)
                            .on_press(Manager::load_more_releases)
                    });
                }
                .gap(Space::SNUG)
                .fill_width()
            })
        });
    section(
        tr!("windows.runners.catalog"),
        column! {
            segmented(FAMILIES.iter().position(|shown| *shown == family).unwrap_or_default())
                .segments(FAMILIES.map(|family| Label::from(family.name())))
                .on_select(Manager::set_family)
                .fill_width();
            page_stack(family as usize, motion::swap(family, releases)).fill_width();
        }
        .gap(Space::NORMAL)
        .fill_width(),
    )
    .any()
}

fn runtime_row(manager: &Manager, id: RuntimeId) -> Element {
    let status = manager.runners_page.runtimes.get(&id);
    let job = manager.runners_page.runtime_job.as_ref();
    let this = job.is_some_and(|job| job.id == id);
    let (badge_view, action) = match status {
        None | Some(Load::Loading) => (
            motion::swap("checking", spinner().extent(Length::px(14.0))),
            None,
        ),
        Some(Load::Failed(error)) => (
            motion::swap(
                ("failed", error.clone()),
                text(error.clone())
                    .caption()
                    .color(palette().danger)
                    .no_wrap(),
            ),
            None,
        ),
        Some(Load::Ready(Status::Missing { latest })) => (
            motion::swap(
                "missing",
                badge(tr!("windows.runtimes.missing")).tint(palette().warning),
            ),
            Some((
                tr!("windows.runtimes.install", version = latest.as_str()),
                false,
            )),
        ),
        Some(Load::Ready(Status::Current { installed })) => (
            motion::swap(
                ("current", installed.as_str().to_owned()),
                badge(tr!(
                    "windows.runtimes.current",
                    version = installed.as_str()
                ))
                .tint(palette().success),
            ),
            None,
        ),
        Some(Load::Ready(Status::Outdated { installed, latest })) => (
            motion::swap(
                ("outdated", installed.as_str().to_owned()),
                badge(tr!(
                    "windows.runtimes.outdated",
                    installed = installed.as_str(),
                    latest = latest.as_str()
                ))
                .tint(palette().warning),
            ),
            Some((tr!("windows.runtimes.update"), true)),
        ),
    };
    let present = matches!(
        status,
        Some(Load::Ready(
            Status::Current { .. } | Status::Outdated { .. }
        ))
    );
    let progress = this.then(|| {
        let job = job.expect("the running install is this runtime");
        row! {
            column! {
                bar(job.fraction);
                text(match job.extracting {
                    true => tr!("windows.runners.extracting"),
                    false => tr!("windows.runners.downloading"),
                })
                .caption()
                .muted();
            }
            .gap(Space::HAIR)
            .grow(1.0);
            button(text(tr!("windows.action.cancel"))).ghost().small().on_press(Manager::cancel_runtime_install);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width()
    });
    column! {
        row! {
            icon(MaterialSymbol::LAYERS).extent(Length::px(20.0)).color(palette().text_muted);
            text(id.title()).label().grow(1.0).min_width(0.0);
            badge_view;
            action.map(|(label, _)| {
                button(text(label))
                    .secondary()
                    .small()
                    .enabled(job.is_none())
                    .on_press(move |manager: &mut Manager| manager.install_runtime(id))
            });
            if present {
                button(text(tr!("windows.action.remove")))
                    .ghost()
                    .small()
                    .enabled(job.is_none())
                    .on_press(move |manager: &mut Manager| manager.ask(Confirm::RemoveRuntime(id)));
            }
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
        collapsible(progress).lead(Space::SNUG).fill_width();
    }
    .padding(Inset::xy(Space::NORMAL, Space::SNUG))
    .fill_width()
    .any()
}

fn runtimes_section(manager: &Manager) -> Element {
    section(
        tr!("windows.runtimes.title"),
        column! {
            text(tr!("windows.runtimes.about")).caption().muted().fill_width();
            column_of(RuntimeId::all().map(|id| runtime_row(manager, id))).gap(Space::HAIR).fill_width();
            failure("runtime-error", manager.runners_page.runtime_error.as_deref());
        }
        .gap(Space::SNUG)
        .fill_width(),
    )
    .any()
}

pub(crate) fn view(manager: &Manager) -> Element {
    let header = row! {
        column! {
            text(tr!("windows.runners.title")).title().bold();
            text(tr!("windows.runners.subtitle")).caption().muted();
        }
        .gap(Space::HAIR)
        .grow(1.0);
        button(labelled(MaterialSymbol::REFRESH, tr!("windows.runners.check")))
            .ghost()
            .on_press(Manager::open_runners_again);
        button(labelled(MaterialSymbol::DRIVE_FOLDER_UPLOAD, tr!("windows.runners.import")))
            .secondary()
            .on_press(Manager::import_runner);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::edges(
        Space::WIDE,
        Space::WIDE,
        Space::NORMAL,
        Space::WIDE,
    ))
    .fill_width();
    column! {
        header;
        scrollable(
            column! {
                failure("runners-error", manager.runners_page.error.as_deref());
                installed_section(manager);
                runtimes_section(manager);
                catalog_section(manager);
            }
            .gap(Space::NORMAL)
            .padding(Inset::edges(Space::NONE, Space::WIDE, Space::WIDE, Space::WIDE))
            .max_width(CONTENT)
            .fill_width(),
        )
        .grow(1.0)
        .fill_width();
    }
    .fill()
    .any()
}
