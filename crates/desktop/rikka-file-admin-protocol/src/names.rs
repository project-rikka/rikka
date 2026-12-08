pub const SERVICE: &str = "os.rikka.FileAdmin1";

pub const OBJECT: &str = "/os/rikka/FileAdmin1";

pub const INTERFACE: &str = "os.rikka.FileAdmin1";

pub const SESSION_INTERFACE: &str = "os.rikka.FileAdmin1.Session";

pub const ACTION: &str = "os.rikka.file-admin";

#[must_use]
pub fn session_path(number: u64) -> String {
    format!("{OBJECT}/session/{number}")
}
