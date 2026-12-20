use std::path::{Path, PathBuf};

use rikka_settings::seam::Settings;
use rikka_settings::{Key, Role, Schema};

const DOMAIN: &str = "rikka.ade";
const PROJECTS: &str = "projects";
const FOLDED: &str = "folded";
const LAST: &str = "last";

#[derive(Debug)]
pub struct Config {
    settings: Option<Settings>,
    projects: Vec<PathBuf>,
    folded: Vec<PathBuf>,
    last: Option<PathBuf>,
}

impl Config {
    #[must_use]
    pub fn load() -> Config {
        let settings = Settings::open(Self::schema())
            .inspect_err(|error| tracing::warn!(%error, "failed to open ADE settings"))
            .ok();
        let paths = |key| {
            read_setting::<Vec<String>>(settings.as_ref(), key)
                .into_iter()
                .map(PathBuf::from)
                .collect()
        };
        let last = read_setting::<String>(settings.as_ref(), LAST);
        Config {
            projects: paths(PROJECTS),
            folded: paths(FOLDED),
            last: (!last.is_empty()).then(|| PathBuf::from(last)),
            settings,
        }
    }

    #[must_use]
    pub fn schema() -> Schema {
        Schema::new(DOMAIN)
            .summary("ADE")
            .key(
                Key::list(PROJECTS, [])
                    .summary("Projects listed in the sidebar, newest added first")
                    .role(Role::State),
            )
            .key(
                Key::list(FOLDED, [])
                    .summary("Projects whose threads are folded away in the sidebar")
                    .role(Role::State),
            )
            .key(
                Key::string(LAST, "")
                    .summary("The project shown when ADE last opened a window")
                    .role(Role::State),
            )
    }

    #[must_use]
    pub fn projects(&self) -> &[PathBuf] {
        &self.projects
    }

    pub fn add_project(&mut self, project: &Path) {
        if self.projects.iter().any(|known| known == project) {
            return;
        }
        self.projects.insert(0, project.to_owned());
        store_paths(self.settings.as_mut(), PROJECTS, &self.projects);
    }

    pub fn remove_project(&mut self, project: &Path) {
        let before = self.projects.len();
        self.projects.retain(|known| known != project);
        if self.projects.len() != before {
            store_paths(self.settings.as_mut(), PROJECTS, &self.projects);
        }
        self.set_folded(project, false);
        if self.last.as_deref() == Some(project) {
            self.last = None;
            write_setting(self.settings.as_mut(), LAST, &String::new());
        }
    }

    #[must_use]
    pub fn is_folded(&self, project: &Path) -> bool {
        self.folded.iter().any(|folded| folded == project)
    }

    pub fn set_folded(&mut self, project: &Path, folded: bool) {
        if self.is_folded(project) == folded {
            return;
        }
        match folded {
            true => self.folded.push(project.to_owned()),
            false => self.folded.retain(|known| known != project),
        }
        store_paths(self.settings.as_mut(), FOLDED, &self.folded);
    }

    #[must_use]
    pub fn last(&self) -> Option<&Path> {
        self.last.as_deref()
    }

    pub fn set_last(&mut self, project: &Path) {
        if self.last.as_deref() == Some(project) {
            return;
        }
        self.last = Some(project.to_owned());
        write_setting(
            self.settings.as_mut(),
            LAST,
            &project.to_string_lossy().into_owned(),
        );
    }
}

fn store_paths(settings: Option<&mut Settings>, key: &str, listed: &[PathBuf]) {
    let paths: Vec<String> = listed
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    write_setting(settings, key, &paths);
}

fn read_setting<T: serde::de::DeserializeOwned + Default>(
    settings: Option<&Settings>,
    key: &str,
) -> T {
    settings
        .and_then(|settings| settings.read(key))
        .unwrap_or_default()
}

fn write_setting(settings: Option<&mut Settings>, key: &str, value: &impl serde::Serialize) {
    if let Some(settings) = settings {
        settings.set_or_warn(key, value);
    }
}
