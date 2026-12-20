use std::sync::Arc;

use rikka_app_manifest::Registration;

use super::Services;

pub(super) fn ensure(services: &Arc<Services>) {
    if services.manifest().is_none() {
        return;
    }
    let services = Arc::clone(services);
    let spawned = std::thread::Builder::new()
        .name("rikka-sdk-register".to_owned())
        .spawn(move || register(&services));
    if let Err(error) = spawned {
        tracing::warn!("failed to register the application: {error}");
    }
}

fn register(services: &Services) {
    let Some(manifest) = services.manifest() else {
        return;
    };
    #[cfg(unix)]
    if rikka_app_manifest::is_installed_system_wide(manifest.id()) {
        return;
    }
    let command = match manifest.command() {
        Some(command) => command.to_vec(),
        None => match std::env::current_exe() {
            Ok(program) => vec![program.to_string_lossy().into_owned()],
            Err(error) => {
                tracing::warn!("not registering: the program's path is unknown: {error}");
                return;
            }
        },
    };
    let Some(data_dir) = rikka_dirs::data_home() else {
        tracing::warn!("not registering: there is no data folder");
        return;
    };
    match Registration::new(manifest, &command).install(&data_dir) {
        Ok(true) => tracing::info!("registered {} with the desktop", manifest.id()),
        Ok(false) => {}
        Err(error) => tracing::warn!("failed to register {}: {error}", manifest.id()),
    }
}
