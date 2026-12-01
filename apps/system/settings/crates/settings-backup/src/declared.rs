use rikka_backup::Configured;
use rikka_nix::{Document, Module};
use settings_declared::{Survey, declare_changes};

use crate::error::Result;

pub fn declare_preferences(
    modules: &mut Vec<Configured>,
    user: &str,
    survey: &Survey,
) -> Result<()> {
    let at = modules
        .iter()
        .position(|configured| configured.module == Module::Settings);
    let mut document = match at {
        Some(at) => Document::parse(modules[at].text.clone()).map_err(rikka_nix::Error::from)?,
        None => Module::Settings.blank(),
    };
    if declare_changes(&mut document, user, survey)? == 0 {
        return Ok(());
    }
    let text = document.to_string();
    match at {
        Some(at) => modules[at].text = text,
        None => modules.push(Configured {
            module: Module::Settings,
            text,
        }),
    }
    Ok(())
}
