use std::fmt::{self, Write as _};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::app::{App, Kind};
use crate::error::{Error, Result, io};
use crate::icons::ICON_SIDE;
use crate::id::AppId;

const PROGRAM: &str = "rikka-windows";

const ENTRY_PREFIX: &str = "rikka-windows-";

const APPLICATIONS: &str = "applications";

const ICON_FOLDER: &str = "icons/hicolor";

const GAME_FALLBACK_ICON: &str = "applications-games";

const APPLICATION_FALLBACK_ICON: &str = "application-x-executable";

const EXEC_RESERVED: &str = " \t\n\"'\\><~|&;$*?#()`";

const EXEC_QUOTED_ESCAPES: &str = "\"`$\\";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopEntries {
    applications: PathBuf,
    icons: PathBuf,
    program: String,
}

impl DesktopEntries {
    pub fn open() -> Result<DesktopEntries> {
        let data_home = rikka_dirs::data_home().ok_or(Error::NoDataHome)?;
        Ok(DesktopEntries::new(data_home))
    }

    #[must_use]
    pub fn new(data_home: impl AsRef<Path>) -> DesktopEntries {
        let data_home = data_home.as_ref();
        DesktopEntries {
            applications: data_home.join(APPLICATIONS),
            icons: data_home
                .join(ICON_FOLDER)
                .join(format!("{ICON_SIDE}x{ICON_SIDE}"))
                .join("apps"),
            program: PROGRAM.to_owned(),
        }
    }

    #[must_use]
    pub fn with_program(mut self, program: impl Into<String>) -> DesktopEntries {
        self.program = program.into();
        self
    }

    #[must_use]
    pub fn entry_path(&self, id: &AppId) -> PathBuf {
        self.applications
            .join(format!("{}.desktop", entry_name(id)))
    }

    #[must_use]
    pub fn icon_path(&self, id: &AppId) -> PathBuf {
        self.icons.join(format!("{}.png", entry_name(id)))
    }

    pub fn install(&self, app: &App, icon: Option<&Path>) -> Result<PathBuf> {
        let installed_icon = self.icon_path(&app.id);
        match icon {
            Some(source) => {
                let bytes = fs::read(source).map_err(io("read", source))?;
                rikka_fs::replace(&installed_icon, bytes).map_err(io("write", &installed_icon))?;
            }
            None => remove_file(&installed_icon)?,
        }
        let path = self.entry_path(&app.id);
        let text = self.render(app, icon.is_some());
        rikka_fs::replace(&path, text).map_err(io("write", &path))?;
        Ok(path)
    }

    pub fn remove(&self, id: &AppId) -> Result<()> {
        remove_file(&self.entry_path(id))?;
        remove_file(&self.icon_path(id))
    }

    fn render(&self, app: &App, has_icon: bool) -> String {
        let icon = match (has_icon, app.kind) {
            (true, _) => entry_name(&app.id),
            (false, Kind::Game) => GAME_FALLBACK_ICON.to_owned(),
            (false, Kind::Application) => APPLICATION_FALLBACK_ICON.to_owned(),
        };
        let categories = match app.kind {
            Kind::Game => "Game;",
            Kind::Application => "Utility;",
        };
        let exec = [self.program.as_str(), "--launch", app.id.as_str()]
            .map(exec_argument)
            .join(" ");
        format!(
            "[Desktop Entry]\nType=Application\nVersion=1.0\nName={}\nExec={}\nTryExec={}\nIcon={}\nTerminal=false\nCategories={categories}\n",
            Escaped(&app.name),
            Escaped(&exec),
            Escaped(&self.program),
            Escaped(&icon),
        )
    }
}

fn entry_name(id: &AppId) -> String {
    format!("{ENTRY_PREFIX}{id}")
}

fn remove_file(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(io("remove", path)(error)),
        _ => Ok(()),
    }
}

fn exec_argument(argument: &str) -> String {
    let reserved = argument.is_empty() || argument.contains(|c| EXEC_RESERVED.contains(c));
    let mut out = String::with_capacity(argument.len() + 2);
    if reserved {
        out.push('"');
    }
    for character in argument.chars() {
        match character {
            '%' => out.push_str("%%"),
            character if reserved && EXEC_QUOTED_ESCAPES.contains(character) => {
                out.push('\\');
                out.push(character);
            }
            character => out.push(character),
        }
    }
    if reserved {
        out.push('"');
    }
    out
}

struct Escaped<'a>(&'a str);

impl fmt::Display for Escaped<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (position, character) in self.0.chars().enumerate() {
            match character {
                '\\' => formatter.write_str("\\\\")?,
                '\n' => formatter.write_str("\\n")?,
                '\r' => formatter.write_str("\\r")?,
                '\t' => formatter.write_str("\\t")?,
                ' ' if position == 0 => formatter.write_str("\\s")?,
                character if character.is_control() => formatter.write_char(' ')?,
                character => formatter.write_char(character)?,
            }
        }
        Ok(())
    }
}
