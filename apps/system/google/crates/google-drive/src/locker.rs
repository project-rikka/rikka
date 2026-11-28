use std::path::Path;
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use futures_util::future::BoxFuture;
use google_locker::{Keyfile, LockerId, LockerKey, Metadata, PREFIX, Placement, Thumbnail};
use rikka_mime::Database;
use rikka_net::{Body, CancelToken, Progress};
use serde_json::{Value, json};

use crate::drive::{Drive, Media};
use crate::error::{Error, Result};
use crate::file::{File, HEADER, KEYFILE_ROLE, LOCKER, ROLE, ROOT_ROLE, Sealing};
use crate::pipe::{self, Pieces};
use crate::scope::Scope;
use crate::shelf::{Shelf, measured};

const KEYFILE_NAME: &str = ".rikka-locker";
const KEYFILE_TYPE: &str = "application/json";
const KEYFILE_LIMIT: usize = 64 * 1024;
const SEALED_TYPE: &str = "application/octet-stream";
const THUMBNAIL_PIXELS: u32 = 256;

#[derive(Clone, Debug)]
pub struct Locker {
    drive: Drive,
    key: Arc<LockerKey>,
    id: String,
    types: Arc<Database>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Carried {
    pub file: File,
    pub left: usize,
}

impl Carried {
    fn stayed(file: &File) -> Carried {
        Carried {
            file: file.clone(),
            left: 1,
        }
    }
}

#[derive(Clone, Copy)]
enum Removal {
    Delete,
    Trash,
}

enum Target<'a> {
    Create { parent: &'a str, name: &'a str },
    Update { file: &'a File },
}

impl Drive {
    pub async fn create_locker(&self, parent: &str, name: &str, keyfile: &Keyfile) -> Result<File> {
        let id = keyfile.id()?.to_string();
        let root = self
            .create_folder_with(json!({
                "name": name,
                "parents": [parent],
                "properties": { LOCKER: id, ROLE: ROOT_ROLE },
            }))
            .await?;
        if let Err(error) = self.store_keyfile(&root.id, &id, keyfile).await {
            if let Err(cleanup) = self.delete(&root.id).await {
                tracing::warn!(
                    "failed to remove an encrypted folder without a key file: {cleanup}"
                );
            }
            return Err(error);
        }
        Ok(root)
    }

    pub async fn keyfiles(&self, locker: &str) -> Result<Vec<(File, Keyfile)>> {
        let locker: LockerId = locker.parse()?;
        let query = format!(
            "properties has {{ key='{LOCKER}' and value='{locker}' }} and \
             properties has {{ key='{ROLE}' and value='{KEYFILE_ROLE}' }} and trashed = false"
        );
        let mut found = self.find(&query).await?;
        found.sort_by_key(|file| !file.owned_by_me);
        let mut keyfiles = Vec::with_capacity(found.len());
        for file in found {
            let stored = self
                .media(&file.id, None, CancelToken::new())
                .await?
                .bytes_limited(KEYFILE_LIMIT)
                .await?;
            match Keyfile::decode(&stored) {
                Ok(keyfile) if keyfile.id().is_ok_and(|id| id == locker) => {
                    keyfiles.push((file, keyfile));
                }
                Ok(_) => tracing::debug!("skipped a key file of another encrypted folder"),
                Err(error) => tracing::debug!("skipped an unreadable key file: {error}"),
            }
        }
        match keyfiles.is_empty() {
            true => Err(Error::NoKeyfile),
            false => Ok(keyfiles),
        }
    }

    pub async fn replace_keyfiles(&self, files: &[File], keyfile: &Keyfile) -> Result<usize> {
        let id = keyfile.id()?.to_string();
        let (deletable, kept): (Vec<&File>, Vec<&File>) =
            files.iter().partition(|file| file.capabilities.can_delete);
        let mut roots: Vec<&str> = deletable
            .iter()
            .filter_map(|file| file.parents.first().map(String::as_str))
            .collect();
        roots.sort_unstable();
        roots.dedup();
        if roots.is_empty() {
            return Err(Error::Forbidden(
                "no key file of this encrypted folder can be replaced".to_owned(),
            ));
        }
        for root in roots {
            self.store_keyfile(root, &id, keyfile).await?;
        }
        for file in deletable {
            self.delete(&file.id).await?;
        }
        Ok(kept.len())
    }

    async fn store_keyfile(&self, root: &str, id: &str, keyfile: &Keyfile) -> Result<File> {
        let metadata = json!({
            "name": KEYFILE_NAME,
            "parents": [root],
            "mimeType": KEYFILE_TYPE,
            "properties": { LOCKER: id, ROLE: KEYFILE_ROLE },
        });
        self.send_media(
            Media::Create(metadata),
            Body::from(keyfile.encode()?),
            CancelToken::new(),
            |_| {},
        )
        .await
    }

    pub fn carry<'a>(
        &'a self,
        file: &'a File,
        from: Option<&'a Locker>,
        into: Option<&'a Locker>,
        parent: &'a str,
        cancel: CancelToken,
        progress: impl Fn(Progress) + Clone + Send + Sync + 'static,
    ) -> BoxFuture<'a, Result<Carried>> {
        Box::pin(async move {
            if file.is_shortcut() || file.is_native() {
                return Ok(Carried::stayed(file));
            }
            let Some(source) = source_of(file, from) else {
                return Ok(Carried::stayed(file));
            };
            if file.is_folder() {
                return self
                    .carry_folder(file, from, into, parent, cancel, progress)
                    .await;
            }
            let mut pieces = pipe::metered(
                self.media(file.target_id(), None, cancel.clone()).await?,
                progress,
            );
            let (plain, metadata) = match source {
                Some(locker) => {
                    let (header, leftover) = pipe::split_header(&mut pieces).await?;
                    let opener = locker.key.open_file(file.target_id(), &header)?;
                    let metadata = opener.metadata().clone();
                    (pipe::opened(leftover, pieces, opener), metadata)
                }
                None => {
                    let metadata = Metadata {
                        size: file.size.ok_or(Error::Malformed("a file without a size"))?,
                        modified: file.modified_time,
                        thumbnail: self.drive_thumbnail(file).await,
                    };
                    (pieces, metadata)
                }
            };
            let stored = match into {
                Some(locker) => {
                    let target = Target::Create {
                        parent,
                        name: &file.name,
                    };
                    locker
                        .store(target, plain, metadata, cancel, |_| {})
                        .await?
                }
                None => {
                    let mut description = json!({
                        "name": file.name,
                        "parents": [parent],
                        "mimeType": file.mime_type,
                    });
                    if let Some(modified) = metadata
                        .modified
                        .and_then(|millis| jiff::Timestamp::from_millisecond(millis).ok())
                    {
                        description["modifiedTime"] = json!(modified.to_string());
                    }
                    let body = Body::stream(plain, Some(metadata.size));
                    self.send_media(Media::Create(description), body, cancel, |_| {})
                        .await?
                }
            };
            let removal = match source {
                Some(_) => Removal::Trash,
                None => Removal::Delete,
            };
            let left = self.discard(file, removal).await?;
            Ok(Carried { file: stored, left })
        })
    }

    async fn carry_folder(
        &self,
        folder: &File,
        from: Option<&Locker>,
        into: Option<&Locker>,
        parent: &str,
        cancel: CancelToken,
        progress: impl Fn(Progress) + Clone + Send + Sync + 'static,
    ) -> Result<Carried> {
        let created = match into {
            Some(locker) => locker.create_folder(parent, &folder.name).await?,
            None => self.create_folder(parent, &folder.name).await?,
        };
        let mut left = 0;
        for child in self.children(&folder.id).await? {
            match child.sealing() {
                Some(Sealing::Keyfile) => continue,
                Some(Sealing::Root) => {
                    left += 1;
                    continue;
                }
                _ => {}
            }
            let child = match from {
                Some(locker) => locker.reveal(child),
                None => child,
            };
            left += self
                .carry(
                    &child,
                    from,
                    into,
                    &created.id,
                    cancel.clone(),
                    progress.clone(),
                )
                .await?
                .left;
        }
        let emptied = self
            .list(&Scope::Folder(folder.id.clone()), None)
            .await?
            .files
            .is_empty();
        left = match (left, emptied) {
            (0, true) => self.discard(folder, Removal::Trash).await?,
            (0, false) => 1,
            (left, _) => left,
        };
        Ok(Carried {
            file: created,
            left,
        })
    }

    async fn discard(&self, file: &File, removal: Removal) -> Result<usize> {
        let discarded = match removal {
            Removal::Trash => self.set_trashed(&file.id, true).await.map(drop),
            Removal::Delete => self.delete(&file.id).await,
        };
        match discarded {
            Ok(()) => Ok(0),
            Err(Error::Forbidden(_)) => Ok(1),
            Err(error) => Err(error),
        }
    }

    async fn drive_thumbnail(&self, file: &File) -> Option<Thumbnail> {
        if !file.has_thumbnail {
            return None;
        }
        let picture = self
            .thumbnail(file, THUMBNAIL_PIXELS)
            .await
            .inspect_err(|error| tracing::debug!("failed to fetch a Drive thumbnail: {error}"))
            .ok()?;
        let (width, height, _) = measured(&picture)?;
        Some(Thumbnail {
            width,
            height,
            picture: picture.to_vec(),
        })
    }
}

impl Locker {
    #[must_use]
    pub fn new(drive: Drive, key: LockerKey, types: Arc<Database>) -> Locker {
        let id = key.id().to_string();
        Locker {
            drive,
            key: Arc::new(key),
            id,
            types,
        }
    }

    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    #[must_use]
    pub fn reveal(&self, file: File) -> File {
        if file.revealed || file.sealed_by() != Some(self.id()) {
            return file;
        }
        let Some(parent) = file.parents.first() else {
            return file;
        };
        let at = Placement {
            item: &file.id,
            parent,
        };
        let name = match self.key.open_name(at, &file.name) {
            Ok(name) => name,
            Err(error) => {
                tracing::debug!("failed to reveal a sealed name in Drive: {error}");
                return file;
            }
        };
        let (mime_type, size) = match file.is_folder() {
            true => (file.mime_type.clone(), None),
            false => (
                self.types
                    .for_name(Path::new(&name))
                    .first()
                    .map_or_else(|| SEALED_TYPE.to_owned(), |mime| mime.as_str().to_owned()),
                file.header_length()
                    .zip(file.size)
                    .and_then(|(header, size)| google_locker::plain_length(header, size)),
            ),
        };
        File {
            revealed: true,
            name,
            mime_type,
            size,
            ..file
        }
    }

    pub async fn create_folder(&self, parent: &str, name: &str) -> Result<File> {
        let id = self.drive.generate_id().await?;
        let at = Placement { item: &id, parent };
        let created = self
            .drive
            .create_folder_with(json!({
                "id": id,
                "name": self.key.seal_name(at, name),
                "parents": [parent],
                "properties": self.member(None),
            }))
            .await?;
        Ok(self.reveal(created))
    }

    pub async fn rename(&self, file: &File, name: &str) -> Result<File> {
        let parent = file
            .parents
            .first()
            .ok_or(Error::Malformed("an item without a folder"))?;
        let renamed = self
            .drive
            .rename(
                &file.id,
                &self.key.seal_name(
                    Placement {
                        item: &file.id,
                        parent,
                    },
                    name,
                ),
            )
            .await?;
        Ok(self.reveal(renamed))
    }

    pub async fn relocate(&self, file: &File, to: &str) -> Result<File> {
        let from = file.parents.join(",");
        let moved = self
            .drive
            .patch(
                &file.id,
                &json!({ "name": self.key.seal_name(Placement { item: &file.id, parent: to }, &file.name) }),
                &[("addParents", to), ("removeParents", from.as_str())],
            )
            .await?;
        Ok(self.reveal(moved))
    }

    pub async fn upload(
        &self,
        source: &Path,
        parent: &str,
        name: &str,
        thumbnail: Option<Thumbnail>,
        cancel: CancelToken,
        progress: impl Fn(Progress) + Send + 'static,
    ) -> Result<File> {
        let (plain, metadata) = read_plain(source, thumbnail).await?;
        self.store(
            Target::Create { parent, name },
            plain,
            metadata,
            cancel,
            progress,
        )
        .await
    }

    pub async fn save(
        &self,
        file: &File,
        source: &Path,
        thumbnail: Option<Thumbnail>,
        cancel: CancelToken,
        progress: impl Fn(Progress) + Send + 'static,
    ) -> Result<File> {
        let (plain, metadata) = read_plain(source, thumbnail).await?;
        self.store(Target::Update { file }, plain, metadata, cancel, progress)
            .await
    }

    pub async fn download(
        &self,
        file: &File,
        destination: &Path,
        cancel: CancelToken,
        progress: impl Fn(Progress) + Send + 'static,
    ) -> Result<()> {
        let mut pieces = pipe::metered(
            self.drive.media(file.target_id(), None, cancel).await?,
            progress,
        );
        let (header, leftover) = pipe::split_header(&mut pieces).await?;
        let opener = self.key.open_file(file.target_id(), &header)?;
        pipe::write_to(pipe::opened(leftover, pieces, opener), destination).await
    }

    pub async fn metadata(&self, file: &File, shelf: &Shelf) -> Result<Metadata> {
        let header = match shelf.header(file) {
            Some(header) => header,
            None => {
                let length = match file.header_length() {
                    Some(length) => length,
                    None => google_locker::header_length(&self.prefix(file, PREFIX).await?)?,
                };
                let header = self.prefix(file, length).await?;
                shelf.keep_header(file, &header)?;
                header
            }
        };
        Ok(self
            .key
            .open_file(file.target_id(), &header)?
            .into_metadata())
    }

    async fn prefix(&self, file: &File, length: usize) -> Result<Vec<u8>> {
        let response = self
            .drive
            .media(file.target_id(), Some(0..length as u64), CancelToken::new())
            .await?;
        pipe::prefix(response, length).await
    }

    async fn store(
        &self,
        target: Target<'_>,
        plain: Pieces,
        metadata: Metadata,
        cancel: CancelToken,
        progress: impl Fn(Progress) + Send + 'static,
    ) -> Result<File> {
        let id = match &target {
            Target::Create { .. } => self.drive.generate_id().await?,
            Target::Update { file } => file.id.clone(),
        };
        let sealer = self.key.seal_file(&id, &metadata);
        let properties = self.member(Some(sealer.header().len()));
        let length = sealer.sealed_length();
        let media = match target {
            Target::Create { parent, name } => Media::Create(json!({
                "id": id,
                "name": self.key.seal_name(Placement { item: &id, parent }, name),
                "parents": [parent],
                "mimeType": SEALED_TYPE,
                "properties": properties,
            })),
            Target::Update { file } => Media::Update {
                id: &file.id,
                metadata: json!({ "properties": properties }),
            },
        };
        let body = Body::stream(pipe::sealed(plain, sealer), Some(length));
        let stored = self.drive.send_media(media, body, cancel, progress).await?;
        Ok(self.reveal(stored))
    }

    fn member(&self, header: Option<usize>) -> Value {
        match header {
            Some(header) => json!({ LOCKER: self.id(), HEADER: header.to_string() }),
            None => json!({ LOCKER: self.id() }),
        }
    }
}

fn source_of<'a>(file: &File, from: Option<&'a Locker>) -> Option<Option<&'a Locker>> {
    match file.sealed_by() {
        None => Some(None),
        Some(locker) => from.filter(|from| from.id() == locker).map(Some),
    }
}

async fn read_plain(source: &Path, thumbnail: Option<Thumbnail>) -> Result<(Pieces, Metadata)> {
    let failed = |error| Error::File {
        path: source.to_owned(),
        source: error,
    };
    let opened = tokio::fs::File::open(source).await.map_err(failed)?;
    let info = opened.metadata().await.map_err(failed)?;
    let modified = info
        .modified()
        .ok()
        .and_then(|moment| moment.duration_since(UNIX_EPOCH).ok())
        .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok());
    let metadata = Metadata {
        size: info.len(),
        modified,
        thumbnail,
    };
    Ok((pipe::reading(opened, source), metadata))
}
