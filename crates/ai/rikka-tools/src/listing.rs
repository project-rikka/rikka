use std::path::{Path, PathBuf};

use rikka_file_edit::Listing;

use crate::words::segments;

const HOME_PREFIXES: [&str; 3] = ["~", "$HOME", "${HOME}"];

pub(crate) fn listing(command: &str) -> Listing {
    let mut listing = Listing::new();
    let mut folder = Some(PathBuf::new());
    for words in segments(command) {
        let Some((name, arguments)) = words.split_first() else {
            continue;
        };
        if name == "cd" {
            folder = match arguments.first() {
                Some(target) if !target.starts_with('-') => {
                    folder.map(|folder| folder.join(expanded(target)))
                }
                _ => None,
            };
            if let Some(entered) = folder.as_ref().and_then(|folder| folder.to_str()) {
                listing = listing.folder(entered);
            }
            continue;
        }
        let Some(folder) = &folder else {
            continue;
        };
        for word in arguments.iter().filter(|word| !word.starts_with('-')) {
            if let Some(named) = folder.join(expanded(word)).to_str() {
                listing = listing.file(named);
            }
        }
    }
    listing
}

fn expanded(word: &str) -> PathBuf {
    let home = rikka_dirs::home();
    HOME_PREFIXES
        .iter()
        .find_map(|prefix| {
            let rest = word.strip_prefix(prefix)?;
            let home = home?;
            match rest.strip_prefix('/') {
                Some(rest) => Some(home.join(rest)),
                None => rest.is_empty().then(|| home.to_owned()),
            }
        })
        .unwrap_or_else(|| Path::new(word).to_owned())
}
