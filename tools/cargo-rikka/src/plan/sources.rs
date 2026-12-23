use std::collections::HashMap;
use std::fmt::Write as _;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result};

use crate::store::Store;
use crate::tree::{Blobs, Digest, File, Folder, Source, Tree};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Stamp {
    modified: i64,
    nanoseconds: i64,
    size: u64,
    inode: u64,
}

impl Stamp {
    fn of(metadata: &std::fs::Metadata) -> Self {
        Self {
            modified: metadata.mtime(),
            nanoseconds: metadata.mtime_nsec(),
            size: metadata.len(),
            inode: metadata.ino(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Sources<'a> {
    store: &'a Store,
    key: String,
    known: HashMap<PathBuf, (Stamp, File)>,
    seen: Mutex<HashMap<PathBuf, (Stamp, File)>>,
}

impl<'a> Sources<'a> {
    pub(crate) fn open(store: &'a Store, workspace: &Path) -> Self {
        let key = format!(
            "sources-{}",
            &blake3::hash(workspace.as_os_str().as_encoded_bytes()).to_hex()[..16]
        );
        let known = store
            .plan(&key)
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .map(|text| text.lines().filter_map(parse).collect())
            .unwrap_or_default();
        Self {
            store,
            key,
            known,
            seen: Mutex::default(),
        }
    }

    pub(crate) fn close(self) -> Result<()> {
        let seen = self
            .seen
            .into_inner()
            .expect("no reader of the sources panics");
        let mut all = self.known;
        let changed = seen
            .iter()
            .any(|(path, record)| all.get(path) != Some(record));
        if !changed {
            return Ok(());
        }
        all.extend(seen);
        let mut text = String::new();
        for (path, (stamp, file)) in &all {
            let Some(path) = path.to_str().filter(|path| !path.contains('\n')) else {
                continue;
            };
            writeln!(
                text,
                "{} {} {} {} {} {} {path}",
                stamp.modified,
                stamp.nanoseconds,
                stamp.size,
                stamp.inode,
                file.digest.hash(),
                u8::from(file.executable)
            )?;
        }
        self.store.remember_plan(&self.key, text.as_bytes())
    }

    pub(crate) fn folder(&self, root: &Path, skipped: &dyn Fn(&Path) -> bool) -> Result<Folder> {
        let mut blobs = Blobs::new();
        let tree = self.read(root, skipped, &mut blobs)?;
        let digest = tree.seal(&mut blobs);
        Ok(Folder { digest, blobs })
    }

    pub(crate) fn unchanging_folder(&self, root: &Path, name: &str) -> Result<Folder> {
        let key = format!(
            "package-{}",
            &blake3::hash(format!("{name} {}", root.display()).as_bytes()).to_hex()[..32]
        );
        if let Some(folder) = self
            .store
            .plan(&key)
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .and_then(|text| restore(root, &text))
        {
            return Ok(folder);
        }
        let mut blobs = Blobs::new();
        let mut listing = String::new();
        let tree = list(root, root, &mut blobs, &mut listing)?;
        let digest = tree.seal(&mut blobs);
        self.store.remember_plan(&key, listing.as_bytes())?;
        Ok(Folder { digest, blobs })
    }

    pub(crate) fn file(&self, path: &Path, blobs: &mut Blobs) -> Result<File> {
        let metadata = std::fs::metadata(path)
            .with_context(|| format!("failed to inspect {}", path.display()))?;
        let stamp = Stamp::of(&metadata);
        let file = match self.known.get(path) {
            Some((known, file)) if *known == stamp => *file,
            _ => digest(path, &metadata)?,
        };
        self.seen
            .lock()
            .expect("no reader of the sources panics")
            .insert(path.to_owned(), (stamp, file));
        blobs.insert(file.digest, Source::File(path.to_owned()));
        Ok(file)
    }

    fn read(
        &self,
        folder: &Path,
        skipped: &dyn Fn(&Path) -> bool,
        blobs: &mut Blobs,
    ) -> Result<Tree> {
        let mut tree = Tree::default();
        for (path, name, is_folder) in entries(folder)? {
            if !is_folder {
                tree.insert_file(&name, self.file(&path, blobs)?)?;
            } else if !skipped(&path) {
                let inner = self.read(&path, skipped, blobs)?;
                tree.insert_tree(name, inner);
            }
        }
        Ok(tree)
    }
}

fn parse(line: &str) -> Option<(PathBuf, (Stamp, File))> {
    let mut words = line.splitn(7, ' ');
    let stamp = Stamp {
        modified: words.next()?.parse().ok()?,
        nanoseconds: words.next()?.parse().ok()?,
        size: words.next()?.parse().ok()?,
        inode: words.next()?.parse().ok()?,
    };
    let digest = Digest::parse(words.next()?, stamp.size)?;
    let executable = words.next()? == "1";
    Some((
        PathBuf::from(words.next()?),
        (stamp, File { digest, executable }),
    ))
}

fn digest(path: &Path, metadata: &std::fs::Metadata) -> Result<File> {
    Ok(File {
        digest: Digest::of_file(path)?,
        executable: metadata.permissions().mode() & 0o111 != 0,
    })
}

fn entries(folder: &Path) -> Result<Vec<(PathBuf, String, bool)>> {
    let failed = || format!("failed to read {}", folder.display());
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).with_context(failed)? {
        let entry = entry.with_context(failed)?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|name| anyhow::anyhow!("{} is not UTF-8", Path::new(&name).display()))?;
        let kind = entry.file_type().with_context(failed)?;
        let path = entry.path();
        let is_folder = match kind.is_symlink() {
            true => path.is_dir(),
            false => kind.is_dir(),
        };
        found.push((path, name, is_folder));
    }
    Ok(found)
}

fn list(root: &Path, folder: &Path, blobs: &mut Blobs, listing: &mut String) -> Result<Tree> {
    let mut tree = Tree::default();
    for (path, name, is_folder) in entries(folder)? {
        if is_folder {
            let inner = list(root, &path, blobs, listing)?;
            tree.insert_tree(name, inner);
            continue;
        }
        let metadata = std::fs::metadata(&path)
            .with_context(|| format!("failed to inspect {}", path.display()))?;
        let file = digest(&path, &metadata)?;
        blobs.insert(file.digest, Source::File(path.clone()));
        tree.insert_file(&name, file)?;
        writeln!(
            listing,
            "{} {} {} {}",
            file.digest.hash(),
            file.digest.size,
            u8::from(file.executable),
            path.strip_prefix(root)?.display()
        )?;
    }
    Ok(tree)
}

fn restore(root: &Path, listing: &str) -> Option<Folder> {
    let mut tree = Tree::default();
    let mut blobs = Blobs::new();
    for line in listing.lines() {
        let mut words = line.splitn(4, ' ');
        let hash = words.next()?;
        let digest = Digest::parse(hash, words.next()?.parse().ok()?)?;
        let executable = words.next()? == "1";
        let path = words.next()?;
        tree.insert_file(path, File { digest, executable }).ok()?;
        blobs.insert(digest, Source::File(root.join(path)));
    }
    let digest = tree.seal(&mut blobs);
    Some(Folder { digest, blobs })
}
