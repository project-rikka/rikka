use std::path::PathBuf;

use rikka_shipped::Shipped;

use crate::error::{Error, Result};

const CHROMIUM: Shipped = Shipped {
    variable: "RIKKA_CHROMIUM_PATH",
    installed: "lib/rikka-chromium",
};

const PROGRAM: &str = "chrome";

pub(crate) fn program() -> Result<PathBuf> {
    CHROMIUM.find(PROGRAM).ok_or(Error::NotInstalled)
}
