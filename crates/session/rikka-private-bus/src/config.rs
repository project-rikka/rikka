use std::io;
use std::path::{Path, PathBuf};

use rikka_secrets_protocol::names::BUS_NAME as KEYRING_NAME;

use crate::error::{Error, Result};

const CONFIG: &str = "bus.conf";

const SERVICES: &str = "services";

const INSTALLED_SERVICES: &str = "share/dbus-1/services";

const SESSION_CONFIG: &str = "share/dbus-1/session.conf";

const RELAY_ARGUMENT: &str = "--relay";

const SESSION_ESSENTIALS: &str = r#"  <type>session</type>
  <keep_umask/>
  <auth>EXTERNAL</auth>
  <standard_session_servicedirs/>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
"#;

#[derive(Debug)]
pub(crate) struct Keyring {
    pub(crate) program: PathBuf,
    pub(crate) bus: String,
}

#[derive(Debug)]
pub(crate) struct Files {
    config: PathBuf,
    services: PathBuf,
    keyring: PathBuf,
}

impl Files {
    pub(crate) fn write(
        folder: &Path,
        daemon: &Path,
        programs: Option<&Path>,
        keyring: Option<&Keyring>,
    ) -> Result<Files> {
        let services = folder.join(SERVICES);
        let files = Files {
            config: folder.join(CONFIG),
            keyring: services.join(format!("{KEYRING_NAME}.service")),
            services,
        };
        std::fs::create_dir_all(&files.services).map_err(|source| Error::Write {
            path: files.services.clone(),
            source,
        })?;
        match keyring {
            Some(keyring) => write(&files.keyring, &keyring_service(keyring))?,
            None => remove(&files.keyring)?,
        }
        let installed = programs
            .map(|prefix| prefix.join(INSTALLED_SERVICES))
            .filter(|services| services.is_dir());
        let session = session_configuration(daemon);
        write(
            &files.config,
            &configuration(&files.services, installed.as_deref(), session.as_deref()),
        )?;
        Ok(files)
    }

    pub(crate) fn config(&self) -> &Path {
        &self.config
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        for removed in [
            std::fs::remove_file(&self.keyring),
            std::fs::remove_dir(&self.services),
            std::fs::remove_file(&self.config),
        ] {
            if let Err(error) = removed
                && error.kind() != io::ErrorKind::NotFound
            {
                tracing::debug!(%error, "failed to remove a private bus file");
            }
        }
    }
}

fn session_configuration(daemon: &Path) -> Option<PathBuf> {
    let found = std::fs::canonicalize(daemon)
        .ok()
        .and_then(|daemon| Some(daemon.parent()?.parent()?.join(SESSION_CONFIG)))
        .filter(|config| config.is_file());
    if found.is_none() {
        tracing::debug!(
            daemon = %daemon.display(),
            "no session configuration beside dbus-daemon; the private bus declares its own"
        );
    }
    found
}

fn configuration(services: &Path, installed: Option<&Path>, session: Option<&Path>) -> String {
    let mut config = String::from(
        "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN\"\n \
         \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n<busconfig>\n",
    );
    for directory in std::iter::once(services).chain(installed) {
        config.push_str(&format!(
            "  <servicedir>{}</servicedir>\n",
            escaped(&directory.to_string_lossy())
        ));
    }
    match session {
        Some(session) => config.push_str(&format!(
            "  <include>{}</include>\n",
            escaped(&session.to_string_lossy())
        )),
        None => config.push_str(SESSION_ESSENTIALS),
    }
    config.push_str("</busconfig>\n");
    config
}

fn keyring_service(keyring: &Keyring) -> String {
    format!(
        "[D-BUS Service]\nName={KEYRING_NAME}\nExec={} {RELAY_ARGUMENT} {}\n",
        quoted(&keyring.program.to_string_lossy()),
        quoted(&keyring.bus)
    )
}

fn remove(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(source) if source.kind() != io::ErrorKind::NotFound => Err(Error::Write {
            path: path.to_path_buf(),
            source,
        }),
        _ => Ok(()),
    }
}

fn write(path: &Path, contents: &str) -> Result<()> {
    std::fs::write(path, contents).map_err(|source| Error::Write {
        path: path.to_path_buf(),
        source,
    })
}

fn quoted(argument: &str) -> String {
    format!("'{}'", argument.replace('\'', r"'\''"))
}

fn escaped(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            other => escaped.push(other),
        }
    }
    escaped
}
