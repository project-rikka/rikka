use rikka_app::prelude::*;
use rikka_ui::Element;
use rikka_widgets::{column, row};
use wine_runners::{Origin, Release, Requirement, Runner};
use wine_runtime::RuntimeId;

use crate::load::loading;
use crate::wine::{Confirm, Job, JobKey, Wine};

fn requirement_label(requirement: &Requirement) -> Label {
    match requirement {
        Requirement::Runtime(runtime) => Label::from(runtime.label()),
        Requirement::Host => tr!("wine.runners.native"),
        Requirement::Unsupported(app_id) => {
            tr!("wine.runners.unsupported", runtime = app_id.as_str())
        }
    }
}

fn progress_view(job: &Job) -> Element {
    let stage = match job.progress.map(|progress| progress.stage) {
        Some(wine_install::Stage::Unpacking) => tr!("wine.install.unpacking"),
        Some(wine_install::Stage::Downloading) | None => tr!("wine.install.downloading"),
    };
    let key = job.key.clone();
    row! {
        column! {
            match job.progress.and_then(|progress| progress.fraction) {
                Some(fraction) => progress(fraction).fill_width().any(),
                None => progress_indeterminate().fill_width().any(),
            };
            text(stage).caption().muted();
        }
        .gap(Space::TIGHT)
        .width(Length::px(180.0));
        button(icon(MaterialSymbol::CLOSE).extent(Length::px(18.0)))
            .ghost()
            .icon_only()
            .on_press(move |wine: &mut Wine| wine.cancel_job(&key))
            .tooltip(tr!("wine.action.cancel"));
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .any()
}

pub(crate) fn view(wine: &Wine) -> Element {
    let runtimes = RuntimeId::ALL.map(|id| {
        let installed = wine.runtimes.iter().find(|runtime| runtime.id == id);
        let detail = match installed.map(|runtime| runtime.version.as_deref()) {
            Some(Some(version)) => tr!("wine.runners.runtime-version", version = version),
            Some(None) => tr!("wine.runners.runtime-installed"),
            None => tr!("wine.runners.runtime-missing"),
        };
        let action = match wine.job(&JobKey::Runtime(id)) {
            Some(job) => progress_view(job),
            None => button(labelled(
                MaterialSymbol::DOWNLOAD,
                match installed {
                    Some(_) => tr!("wine.action.update"),
                    None => tr!("wine.action.install"),
                },
            ))
            .secondary()
            .on_press(move |wine: &mut Wine| wine.install_runtime(id, None))
            .any(),
        };
        row! {
            column! {
                text(id.label()).label().semibold();
                motion::swap(detail.to_string(), text(detail).caption().muted());
            }
            .gap(Space::HAIR)
            .grow(1.0)
            .min_width(0.0);
            motion::swap(wine.job(&JobKey::Runtime(id)).is_some(), action);
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .fill_width()
        .any()
    });
    let installed: Vec<Element> = wine
        .runners
        .iter()
        .map(|runner| installed_row(wine, runner))
        .collect();
    let installed = match installed.is_empty() {
        true => text(tr!("wine.runners.none")).caption().muted().any(),
        false => column_of(installed).gap(Space::NORMAL).fill_width().any(),
    };
    let available = wine.releases.iter().map(|(source, load)| {
        let source = *source;
        column! {
            heading(source.name());
            card(loading(load, |releases: &Vec<Release>| {
                column_of(releases.iter().map(|release| release_row(wine, release)).collect::<Vec<_>>())
                    .gap(Space::NORMAL)
                    .fill_width()
            }));
        }
        .gap(Space::SNUG)
        .fill_width()
        .any()
    });
    let body = column! {
        row! {
            text(tr!("wine.runners.title")).title().bold().grow(1.0);
            button(labelled(MaterialSymbol::REFRESH, tr!("wine.runners.refresh")))
                .ghost()
                .on_press(|wine: &mut Wine| {
                    wine.reload_runners();
                    wine.load_releases(true);
                });
        }
        .align_items(Align::Center)
        .fill_width();
        heading(tr!("wine.runners.runtimes"));
        card(column_of(runtimes).gap(Space::NORMAL).fill_width());
        heading(tr!("wine.runners.installed-title"));
        card(installed);
        column_of(available).gap(Space::ROOMY).fill_width();
    }
    .gap(Space::NORMAL)
    .padding(Inset::all(Space::WIDE))
    .max_width(900.0)
    .fill_width();
    scrollable(body).fill().any()
}

fn installed_row(wine: &Wine, runner: &Runner) -> Element {
    let used = wine
        .bottles
        .iter()
        .filter(|bottle| bottle.config.runner == runner.name)
        .count();
    let removed = runner.name.clone();
    row! {
        column! {
            text(runner.display_name.clone()).label().semibold();
            text(requirement_label(&runner.requirement)).caption().muted();
            row! {
                if let Some(source) = runner.source {
                    badge(source.name()).tint(palette().accent);
                }
                if runner.capabilities.wayland {
                    badge(tr!("wine.runners.wayland")).tint(palette().success);
                }
                if runner.capabilities.winetricks {
                    badge(tr!("wine.runners.winetricks")).tint(palette().success);
                }
                if runner.origin == Origin::Steam {
                    badge(tr!("wine.runners.from-steam")).tint(palette().text_muted);
                }
                if used > 0 {
                    badge(tr!("wine.runners.used", count = &used.to_string())).tint(palette().text_muted);
                }
            }
            .gap(Space::TIGHT);
        }
        .gap(Space::TIGHT)
        .grow(1.0)
        .min_width(0.0);
        if runner.origin == Origin::Managed {
            button(labelled(MaterialSymbol::DELETE, tr!("wine.action.remove")))
                .ghost()
                .enabled(used == 0)
                .on_press(move |wine: &mut Wine| wine.ask(Confirm::RemoveRunner(removed.clone())));
        }
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center)
    .fill_width()
    .any()
}

fn release_row(wine: &Wine, release: &Release) -> Element {
    let installed = wine.runners.iter().any(|runner| runner.name == release.tag);
    let job = wine.job(&JobKey::Runner(release.tag.clone()));
    let wanted = release.clone();
    let action = match (installed, job) {
        (_, Some(job)) => progress_view(job),
        (true, None) => badge(tr!("wine.dependencies.installed"))
            .symbol(MaterialSymbol::CHECK)
            .tint(palette().success)
            .any(),
        (false, None) => button(labelled(
            MaterialSymbol::DOWNLOAD,
            tr!("wine.action.install"),
        ))
        .secondary()
        .on_press(move |wine: &mut Wine| wine.install_runner(wanted.clone(), false))
        .any(),
    };
    let detail = match &release.published {
        Some(date) => format!("{date} · {}", rikka_format::format_bytes(release.size)),
        None => rikka_format::format_bytes(release.size),
    };
    row! {
        column! {
            text(release.title.clone()).label();
            text(detail).caption().muted();
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .min_width(0.0);
        motion::swap((installed, job.is_some()), action);
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center)
    .fill_width()
    .any()
}
