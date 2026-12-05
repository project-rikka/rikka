use std::sync::atomic::{AtomicBool, Ordering};

use launcher_meta::Platform;
use launcher_release::{Manifest, Upgrades};
use rikka_app::prelude::*;
use rikka_net::CancelToken;

use crate::launcher::Launcher;
use crate::release;

static OWNED: AtomicBool = AtomicBool::new(false);

fn upgrades() -> Result<Upgrades, String> {
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    Upgrades::beside(&executable).map_err(|error| error.to_string())
}

pub(crate) fn owned() {
    OWNED.store(true, Ordering::Relaxed);
    match upgrades() {
        Ok(upgrades) => upgrades.clean(),
        Err(reason) => tracing::warn!("failed to locate the launcher's updates: {reason}"),
    }
}

pub(crate) fn apply_on_exit() {
    let Some(running) = release::running() else {
        return;
    };
    if !OWNED.load(Ordering::Relaxed) {
        return;
    }
    match upgrades().and_then(|upgrades| upgrades.apply(running).map_err(|error| error.to_string()))
    {
        Ok(Some(version)) => tracing::info!("updated the launcher to {version}"),
        Ok(None) => {}
        Err(reason) => tracing::error!("failed to apply the launcher update: {reason}"),
    }
}

pub(crate) fn offer(launcher: &mut Launcher, manifest: &Manifest) {
    let Some(running) = release::running() else {
        return;
    };
    if manifest.version <= running {
        return;
    }
    let Some(asset) = manifest
        .platform(Platform::current())
        .and_then(|platform| platform.launcher.clone())
    else {
        return;
    };
    let Some(services) = launcher.services() else {
        return;
    };
    let upgrades = match upgrades() {
        Ok(upgrades) => upgrades,
        Err(reason) => {
            launcher.fail(tr!("launcher.update.failed", reason = reason.as_str()));
            return;
        }
    };
    let version = manifest.version;
    spawn_keyed(
        "launcher-upgrade",
        async move {
            upgrades
                .stage(
                    services.updater.releases(),
                    version,
                    &asset,
                    CancelToken::new(),
                )
                .await
                .map_err(|error| error.to_string())
        },
        move |launcher: &mut Launcher, staged: Result<(), String>| match staged {
            Ok(()) => launcher.tell(tr!("launcher.update.ready", version = &version.to_string())),
            Err(reason) => launcher.fail(tr!("launcher.update.failed", reason = reason.as_str())),
        },
    );
}
