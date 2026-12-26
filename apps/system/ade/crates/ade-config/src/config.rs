use std::path::{Path, PathBuf};

use rikka_settings::seam::Settings;
use rikka_settings::{Key, Role, Schema};

const DOMAIN: &str = "rikka.ade";
const PROJECTS: &str = "projects";
const FOLDED: &str = "folded";
const PINNED: &str = "pinned";
const LAST: &str = "last";
const TRUSTED: &str = "trusted";
const SIDEBAR_HIDDEN: &str = "sidebar-hidden";
const TOOL_DETAILS: &str = "tool-details";

const WORKTREES: &str = ".rikka/worktrees";

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Pin {
    pub project: PathBuf,
    pub thread: String,
}

#[derive(Debug)]
pub struct Config {
    settings: Option<Settings>,
    projects: Vec<PathBuf>,
    folded: Vec<PathBuf>,
    pinned: Vec<Pin>,
    trusted: Vec<PathBuf>,
    last: Option<PathBuf>,
    sidebar_hidden: bool,
    tool_details: bool,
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
            trusted: paths(TRUSTED),
            pinned: read_setting(settings.as_ref(), PINNED),
            last: (!last.is_empty()).then(|| PathBuf::from(last)),
            sidebar_hidden: read_setting(settings.as_ref(), SIDEBAR_HIDDEN),
            tool_details: read_setting(settings.as_ref(), TOOL_DETAILS),
            settings,
        }
    }

    #[must_use]
    pub fn schema() -> Schema {
        Schema::new(DOMAIN)
            .summary("ADE")
            .key(
                Key::list(PROJECTS, [])
                    .summary("Projects listed in the sidebar, in sidebar order")
                    .role(Role::State),
            )
            .key(
                Key::list(FOLDED, [])
                    .summary("Projects collapsed in the sidebar")
                    .role(Role::State),
            )
            .key(
                Key::list(PINNED, [])
                    .summary("Threads pinned to the top of the sidebar, in sidebar order")
                    .role(Role::State),
            )
            .key(
                Key::list(TRUSTED, [])
                    .summary("Folders trusted to run their own programs and instructions")
                    .role(Role::State),
            )
            .key(
                Key::string(LAST, "")
                    .summary("Project shown when ADE last opened a window")
                    .role(Role::State),
            )
            .key(
                Key::bool(SIDEBAR_HIDDEN, false)
                    .summary("Whether the sidebar is hidden")
                    .role(Role::State),
            )
            .key(
                Key::bool(TOOL_DETAILS, false)
                    .summary("Whether conversations show every tool call unfolded")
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

    pub fn move_project(&mut self, project: &Path, before: Option<&Path>) {
        if moved(
            &mut self.projects,
            |known| known == project,
            |known| Some(known.as_path()) == before,
        ) {
            store_paths(self.settings.as_mut(), PROJECTS, &self.projects);
        }
    }

    pub fn remove_project(&mut self, project: &Path) {
        let before = self.projects.len();
        self.projects.retain(|known| known != project);
        if self.projects.len() != before {
            store_paths(self.settings.as_mut(), PROJECTS, &self.projects);
        }
        self.set_folded(project, false);
        self.distrust(project);
        let pins = self.pinned.len();
        self.pinned.retain(|pin| pin.project != project);
        if self.pinned.len() != pins {
            write_setting(self.settings.as_mut(), PINNED, &self.pinned);
        }
        if self.last.as_deref() == Some(project) {
            self.last = None;
            write_setting(self.settings.as_mut(), LAST, &String::new());
        }
    }

    /// Whether the person trusts `project`, either itself or as a worktree ADE made for a
    /// trusted project.
    #[must_use]
    pub fn is_trusted(&self, project: &Path) -> bool {
        let Ok(project) = project.canonicalize() else {
            return false;
        };
        self.trusted.iter().any(|trusted| {
            project == *trusted
                || project
                    .strip_prefix(trusted.join(WORKTREES))
                    .is_ok_and(|inside| inside.components().next().is_some())
        })
    }

    pub fn trust(&mut self, project: &Path) {
        if self.is_trusted(project) {
            return;
        }
        match project.canonicalize() {
            Ok(project) => {
                self.trusted.push(project);
                store_paths(self.settings.as_mut(), TRUSTED, &self.trusted);
            }
            Err(error) => {
                tracing::warn!(%error, "failed to trust {}", project.display());
            }
        }
    }

    fn distrust(&mut self, project: &Path) {
        let canonical = project.canonicalize().ok();
        let before = self.trusted.len();
        self.trusted
            .retain(|trusted| trusted != project && Some(trusted) != canonical.as_ref());
        if self.trusted.len() != before {
            store_paths(self.settings.as_mut(), TRUSTED, &self.trusted);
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
    pub fn pinned(&self) -> &[Pin] {
        &self.pinned
    }

    #[must_use]
    pub fn is_pinned(&self, project: &Path, thread: &str) -> bool {
        self.pinned
            .iter()
            .any(|pin| pin.project == project && pin.thread == thread)
    }

    pub fn pin(&mut self, pin: Pin) {
        if self.is_pinned(&pin.project, &pin.thread) {
            return;
        }
        self.pinned.push(pin);
        write_setting(self.settings.as_mut(), PINNED, &self.pinned);
    }

    pub fn unpin(&mut self, project: &Path, thread: &str) {
        if !self.is_pinned(project, thread) {
            return;
        }
        self.pinned
            .retain(|pin| pin.project != project || pin.thread != thread);
        write_setting(self.settings.as_mut(), PINNED, &self.pinned);
    }

    pub fn move_pin(&mut self, pin: &Pin, before: Option<&Pin>) {
        if moved(
            &mut self.pinned,
            |known| known == pin,
            |known| Some(known) == before,
        ) {
            write_setting(self.settings.as_mut(), PINNED, &self.pinned);
        }
    }

    #[must_use]
    pub fn hides_sidebar(&self) -> bool {
        self.sidebar_hidden
    }

    pub fn set_hides_sidebar(&mut self, hidden: bool) {
        self.sidebar_hidden = hidden;
        write_setting(self.settings.as_mut(), SIDEBAR_HIDDEN, &hidden);
    }

    #[must_use]
    pub fn shows_tool_details(&self) -> bool {
        self.tool_details
    }

    pub fn set_shows_tool_details(&mut self, shown: bool) {
        self.tool_details = shown;
        write_setting(self.settings.as_mut(), TOOL_DETAILS, &shown);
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

fn moved<T>(
    listed: &mut Vec<T>,
    is_moved: impl Fn(&T) -> bool,
    is_before: impl Fn(&T) -> bool,
) -> bool {
    let Some(from) = listed.iter().position(&is_moved) else {
        return false;
    };
    let item = listed.remove(from);
    let to = listed.iter().position(&is_before).unwrap_or(listed.len());
    listed.insert(to, item);
    to != from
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
