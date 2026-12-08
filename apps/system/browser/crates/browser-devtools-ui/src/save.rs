use std::path::{Path, PathBuf};

use base64::Engine;
use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse, Filter};
use rikka_types::WindowIdentifier;

enum Contents {
    Bytes(Vec<u8>),
    File(PathBuf),
}

impl Contents {
    fn write_to(&self, path: &Path) -> std::io::Result<()> {
        match self {
            Contents::Bytes(bytes) => rikka_fs::replace(path, bytes),
            Contents::File(source) => rikka_fs::replace(path, &std::fs::read(source)?),
        }
    }
}

fn chosen(response: Result<ChooserResponse, rikka_dialog::Error>) -> Option<PathBuf> {
    match response {
        Ok(ChooserResponse::Files(files)) => files.into_iter().next(),
        Ok(_) => None,
        Err(error) => {
            tracing::warn!(%error, "failed to ask for a file");
            None
        }
    }
}

pub(crate) fn pick_file(
    title: String,
    parent: Option<WindowIdentifier>,
    filter: Filter,
) -> Option<PathBuf> {
    chosen(Chooser::open(title).parent(parent).filter(filter).run())
}

fn save(name: String, contents: Contents) {
    let title = tr!("devtools.common.save").to_string();
    let parent = window_identifier();
    spawn_blocking(
        move || {
            let path = chosen(Chooser::save(title).parent(parent).current_name(name).run())?;
            if let Err(error) = contents.write_to(&path) {
                tracing::warn!(%error, path = %path.display(), "failed to save devtools export");
            }
            Some(())
        },
        |_: Option<()>| {},
    );
}

pub(crate) fn save_text(text: String, name: String) {
    save(name, Contents::Bytes(text.into_bytes()));
}

pub(crate) fn save_file(source: PathBuf, name: String) {
    save(name, Contents::File(source));
}

pub(crate) fn save_data_url(data: &str, filename: Option<&str>) {
    let Some((header, encoded)) = data.split_once(',') else {
        return;
    };
    if !header.ends_with(";base64") {
        return;
    }
    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(encoded) else {
        tracing::warn!("screenshot data is not base64");
        return;
    };
    let name = filename
        .and_then(|name| name.rsplit('/').next())
        .filter(|name| !name.is_empty())
        .unwrap_or("screenshot.png")
        .to_owned();
    save(name, Contents::Bytes(bytes));
}
