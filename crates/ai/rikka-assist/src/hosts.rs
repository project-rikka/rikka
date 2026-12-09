use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::{Map, Value, json};

use crate::error::RegisterError;
use crate::relay::RELAY_FLAG;

const SERVER_PREFIX: &str = "rikka-";
const SERVERS: &str = "mcpServers";
const STDIO: &str = "stdio";
const CLAUDE_FOLDER: &str = "Claude";
const CLAUDE_CONFIG: &str = "claude_desktop_config.json";
#[cfg(windows)]
const CLAUDE_PACKAGE: &str = r"Packages\Claude_pzs8sxrjxfjjc\LocalCache\Roaming\Claude";
const CLAUDE_CODE: &str = "claude";
const VS_CODE_INSTALL: &str = "vscode:mcp/install?";
const GROK_BUILD_INSTALL: &str = "cursor://anysphere.cursor-deeplink/mcp/install";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum McpHost {
    ClaudeDesktop,
    ClaudeCode,
    VsCode,
    GrokBuild,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registration {
    name: String,
    command: PathBuf,
    arguments: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Registered {
    Configured(Vec<PathBuf>),
    Added,
    Handed,
}

impl McpHost {
    pub const ALL: [McpHost; 4] = [
        McpHost::ClaudeDesktop,
        McpHost::ClaudeCode,
        McpHost::VsCode,
        McpHost::GrokBuild,
    ];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            McpHost::ClaudeDesktop => "Claude Desktop",
            McpHost::ClaudeCode => "Claude Code",
            McpHost::VsCode => "VS Code",
            McpHost::GrokBuild => "Grok Build",
        }
    }

    #[must_use]
    pub fn is_present(self) -> bool {
        match self {
            McpHost::ClaudeDesktop => !claude_folders().is_empty(),
            McpHost::ClaudeCode => rikka_open::find(CLAUDE_CODE).is_some(),
            McpHost::VsCode | McpHost::GrokBuild => true,
        }
    }
}

impl Registration {
    pub fn for_kit(kit: &str) -> io::Result<Registration> {
        let current = std::env::current_exe()?;
        let stable = current
            .file_stem()
            .and_then(|stem| stem.to_str())
            .and_then(rikka_open::find)
            .filter(|found| is_same_file(found, &current));
        Ok(Registration {
            name: format!("{SERVER_PREFIX}{}", kit.to_ascii_lowercase()),
            command: stable.unwrap_or(current),
            arguments: vec![RELAY_FLAG.to_owned()],
        })
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn snippet(&self) -> String {
        let mut servers = Map::new();
        servers.insert(self.name.clone(), self.entry());
        let mut root = Map::new();
        root.insert(SERVERS.to_owned(), Value::Object(servers));
        serde_json::to_string_pretty(&root).unwrap_or_default()
    }

    pub fn register(&self, host: McpHost) -> Result<Registered, RegisterError> {
        match host {
            McpHost::ClaudeDesktop => self.configure_claude_desktop(),
            McpHost::ClaudeCode => self.add_to_claude_code(),
            McpHost::VsCode => {
                let mut described = self.typed_entry();
                described.insert(String::from("name"), json!(self.name));
                let encoded = encoded(&Value::Object(described).to_string());
                rikka_open::open(&format!("{VS_CODE_INSTALL}{encoded}"))?;
                Ok(Registered::Handed)
            }
            McpHost::GrokBuild => {
                let config = STANDARD.encode(self.entry().to_string());
                let link = format!(
                    "{GROK_BUILD_INSTALL}?name={}&config={}",
                    encoded(&self.name),
                    encoded(&config)
                );
                rikka_open::open(&link)?;
                Ok(Registered::Handed)
            }
        }
    }

    fn entry(&self) -> Value {
        json!({
            "command": self.command.to_string_lossy(),
            "args": self.arguments,
        })
    }

    fn typed_entry(&self) -> Map<String, Value> {
        let mut typed = Map::new();
        typed.insert(String::from("type"), json!(STDIO));
        if let Value::Object(entry) = self.entry() {
            typed.extend(entry);
        }
        typed
    }

    fn configure_claude_desktop(&self) -> Result<Registered, RegisterError> {
        let folders = claude_folders();
        if folders.is_empty() {
            return Err(RegisterError::Absent(McpHost::ClaudeDesktop));
        }
        let mut written = Vec::with_capacity(folders.len());
        for folder in folders {
            let path = folder.join(CLAUDE_CONFIG);
            self.merge_into(&path)?;
            written.push(path);
        }
        Ok(Registered::Configured(written))
    }

    fn merge_into(&self, path: &Path) -> Result<(), RegisterError> {
        let mut root = match std::fs::read(path) {
            Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
                Ok(Value::Object(root)) => root,
                _ => return Err(RegisterError::Malformed(path.to_path_buf())),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => Map::new(),
            Err(source) => {
                return Err(RegisterError::Read {
                    path: path.to_path_buf(),
                    source,
                });
            }
        };
        let servers = root
            .entry(SERVERS)
            .or_insert_with(|| Value::Object(Map::new()));
        let Value::Object(servers) = servers else {
            return Err(RegisterError::Malformed(path.to_path_buf()));
        };
        servers.insert(self.name.clone(), self.entry());
        let mut written = serde_json::to_string_pretty(&root).unwrap_or_default();
        written.push('\n');
        rikka_fs::replace(path, written).map_err(|source| RegisterError::Write {
            path: path.to_path_buf(),
            source,
        })
    }

    fn add_to_claude_code(&self) -> Result<Registered, RegisterError> {
        let program =
            rikka_open::find(CLAUDE_CODE).ok_or(RegisterError::Absent(McpHost::ClaudeCode))?;
        let removed = run(&program, &["mcp", "remove", "--scope", "user", &self.name])?;
        if !removed.status.success() {
            tracing::debug!("{} was not yet registered with Claude Code", self.name);
        }
        let entry = Value::Object(self.typed_entry()).to_string();
        let added = run(
            &program,
            &["mcp", "add-json", "--scope", "user", &self.name, &entry],
        )?;
        if !added.status.success() {
            return Err(RegisterError::Refused {
                program: CLAUDE_CODE.to_owned(),
                output: said(&added),
            });
        }
        Ok(Registered::Added)
    }
}

fn claude_folders() -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = rikka_dirs::config_home()
        .map(|home| home.join(CLAUDE_FOLDER))
        .into_iter()
        .collect();
    #[cfg(windows)]
    folders.extend(rikka_dirs::data_home().map(|home| home.join(CLAUDE_PACKAGE)));
    folders.retain(|folder| folder.is_dir());
    folders
}

fn run(program: &Path, arguments: &[&str]) -> Result<Output, RegisterError> {
    Command::new(program)
        .args(arguments)
        .output()
        .map_err(|source| RegisterError::Run {
            program: program.display().to_string(),
            source,
        })
}

fn said(output: &Output) -> String {
    let text = [&output.stderr, &output.stdout]
        .into_iter()
        .map(|bytes| String::from_utf8_lossy(bytes).trim().to_owned())
        .filter(|text| !text.is_empty())
        .collect::<Vec<String>>()
        .join("\n");
    match text.is_empty() {
        true => format!("it exited with {}", output.status),
        false => text,
    }
}

fn encoded(text: &str) -> String {
    utf8_percent_encode(text, NON_ALPHANUMERIC).to_string()
}

fn is_same_file(left: &Path, right: &Path) -> bool {
    match (left.canonicalize(), right.canonicalize()) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}
