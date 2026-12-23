use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::io::ErrorKind;
use std::ops::Bound;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use anyhow::{Context, Result, bail};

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
    files: BTreeSet<PathBuf>,
    known: HashMap<PathBuf, (Stamp, Digest)>,
    seen: Mutex<HashMap<PathBuf, (Stamp, Digest)>>,
}

impl<'a> Sources<'a> {
    pub(crate) fn open(store: &'a Store, root: &Path) -> Result<Self> {
        let key = format!(
            "digests-{}",
            &blake3::hash(root.as_os_str().as_encoded_bytes()).to_hex()[..16]
        );
        let known = store
            .plan(&key)
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .map(|text| text.lines().filter_map(parse).collect())
            .unwrap_or_default();
        Ok(Self {
            store,
            key,
            files: tracked(root)?,
            known,
            seen: Mutex::default(),
        })
    }

    pub(crate) fn files(&self) -> impl Iterator<Item = &Path> {
        self.files.iter().map(PathBuf::as_path)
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
        for (path, (stamp, digest)) in &all {
            let Some(path) = path.to_str().filter(|path| !path.contains('\n')) else {
                continue;
            };
            writeln!(
                text,
                "{} {} {} {} {} {path}",
                stamp.modified,
                stamp.nanoseconds,
                stamp.size,
                stamp.inode,
                digest.hash()
            )?;
        }
        self.store.remember_plan(&self.key, text.as_bytes())
    }

    pub(crate) fn folder(&self, root: &Path, skipped: &dyn Fn(&Path) -> bool) -> Result<Folder> {
        let mut blobs = Blobs::new();
        let mut tree = Tree::default();
        let mut judged = HashMap::from([(root, false)]);
        let below = self
            .files
            .range::<Path, _>((Bound::Included(root), Bound::Unbounded))
            .take_while(|path| path.starts_with(root));
        for path in below {
            if is_skipped(path.parent().unwrap_or(root), skipped, &mut judged) {
                continue;
            }
            let Some(file) = self.found(path)? else {
                continue;
            };
            let inside = path
                .strip_prefix(root)?
                .to_str()
                .with_context(|| format!("{} is not UTF-8", path.display()))?;
            tree.insert_file(inside, file)?;
            blobs.insert(file.digest, Source::File(path.clone()));
        }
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
        let file = self
            .found(path)?
            .with_context(|| format!("{} does not exist", path.display()))?;
        blobs.insert(file.digest, Source::File(path.to_owned()));
        Ok(file)
    }

    pub(crate) fn found(&self, path: &Path) -> Result<Option<File>> {
        let metadata = match std::fs::metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(error).with_context(|| format!("failed to inspect {}", path.display()));
            }
        };
        let stamp = Stamp::of(&metadata);
        let digest = match self.known.get(path) {
            Some((known, digest)) if *known == stamp => *digest,
            _ => Digest::of_file(path)?,
        };
        self.seen
            .lock()
            .expect("no reader of the sources panics")
            .insert(path.to_owned(), (stamp, digest));
        Ok(Some(File {
            digest,
            executable: is_executable(&metadata),
        }))
    }
}

fn tracked(root: &Path) -> Result<BTreeSet<PathBuf>> {
    let output = Command::new("git")
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .current_dir(root)
        .output()
        .context("failed to start git")?;
    if !output.status.success() {
        bail!(
            "git failed to list the sources:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let listed = String::from_utf8(output.stdout).context("a source's path is not UTF-8")?;
    Ok(listed
        .split_terminator('\0')
        .map(|path| root.join(path))
        .collect())
}

fn is_skipped<'p>(
    folder: &'p Path,
    skipped: &dyn Fn(&Path) -> bool,
    judged: &mut HashMap<&'p Path, bool>,
) -> bool {
    if let Some(&known) = judged.get(folder) {
        return known;
    }
    let outside = folder
        .parent()
        .is_some_and(|parent| is_skipped(parent, skipped, judged));
    let verdict = outside || skipped(folder);
    judged.insert(folder, verdict);
    verdict
}

fn is_executable(metadata: &std::fs::Metadata) -> bool {
    metadata.permissions().mode() & 0o111 != 0
}

fn parse(line: &str) -> Option<(PathBuf, (Stamp, Digest))> {
    let mut words = line.splitn(6, ' ');
    let stamp = Stamp {
        modified: words.next()?.parse().ok()?,
        nanoseconds: words.next()?.parse().ok()?,
        size: words.next()?.parse().ok()?,
        inode: words.next()?.parse().ok()?,
    };
    let digest = Digest::parse(words.next()?, stamp.size)?;
    Some((PathBuf::from(words.next()?), (stamp, digest)))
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
        let file = File {
            digest: Digest::of_file(&path)?,
            executable: is_executable(&metadata),
        };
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
