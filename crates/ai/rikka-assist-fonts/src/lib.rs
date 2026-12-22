//! The installed font families, as tools list and refuse them.

use rikka_text::installed_families;

/// The families whose name holds `search`, one per line; every family without it.
pub fn listed(search: Option<&str>) -> Result<String, String> {
    let sought = search.unwrap_or_default().trim().to_lowercase();
    let families: Vec<String> = installed_families()
        .into_iter()
        .filter(|family| family.to_lowercase().contains(&sought))
        .collect();
    match families.is_empty() {
        true => Err(format!("no installed font family holds \"{sought}\"")),
        false => Ok(families.join("\n")),
    }
}

/// Refuses a family that is not installed, naming the closest ones.
pub fn check(family: &str) -> Result<(), String> {
    match rikka_text::is_installed_family(family) {
        true => Ok(()),
        false => Err(
            match rikka_assist_steps::unknown(
                "installed font family",
                family,
                installed_families().iter().map(String::as_str),
            ) {
                near if near.contains("did you mean") => near,
                _ => {
                    format!("there is no installed font family \"{family}\"; list them with Fonts")
                }
            },
        ),
    }
}
