use std::io::{self, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use rikka_file_admin::{Access, Admin};
use rikka_file_kind::{Kind, Media};
use rikka_text_file::TextFile;

#[derive(Debug)]
pub(crate) struct OpenFile {
    path: PathBuf,
    name: String,
    media: io::Result<Option<Media>>,
    access: Access,
    text: Option<TextFile>,
}

impl OpenFile {
    pub(crate) fn open(path: PathBuf) -> Self {
        let media = rikka_file_kind::probe(&path);
        Self {
            name: name_of(&path),
            path,
            media,
            access: Access::User,
            text: None,
        }
    }

    pub(crate) fn open_as_admin(path: PathBuf) -> Self {
        let (media, text) = match read_as_admin(&path) {
            Ok((media, text)) => (Ok(media), text),
            Err(error) => (Err(error), None),
        };
        Self {
            name: name_of(&path),
            path,
            media,
            access: Access::Admin,
            text,
        }
    }

    pub(crate) fn empty() -> Self {
        Self {
            path: PathBuf::new(),
            name: String::new(),
            media: Ok(None),
            access: Access::User,
            text: None,
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn media(&self) -> Option<Media> {
        *self.media.as_ref().ok()?
    }

    pub(crate) fn kind(&self) -> Option<Kind> {
        self.media().map(Media::kind)
    }

    pub(crate) fn error(&self) -> Option<&io::Error> {
        self.media.as_ref().err()
    }

    pub(crate) fn access(&self) -> Access {
        self.access
    }

    pub(crate) fn take_text(&mut self) -> Option<TextFile> {
        self.text.take()
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn read_as_admin(path: &Path) -> io::Result<(Option<Media>, Option<TextFile>)> {
    let mut file = Admin::open()?.open_file(path)?;
    let media = rikka_file_kind::probe_file(path, file.try_clone()?)?;
    let text = match media {
        Some(media) if media.kind() == Kind::Text => {
            file.seek(SeekFrom::Start(0))?;
            Some(TextFile::from_file(file, None)?)
        }
        _ => None,
    };
    Ok((media, text))
}
