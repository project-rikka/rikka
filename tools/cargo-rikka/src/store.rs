use std::collections::HashSet;
use std::fs::{File as Handle, OpenOptions, Permissions};
use std::io::{ErrorKind, Seek, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result, bail};
use prost::Message;
use rustix::fs::{FlockOperation, flock, ioctl_ficlone};
use rustix::io::Errno;

use crate::protocol::reapi;
use crate::tree::{Digest, File, Source};

const BLOBS: &str = "blobs";
const PLANS: &str = "plans";
const PASSED: &str = "passed";
const PRESENT: &str = "present";
const DOWNLOADS: &str = "downloads";
const LOCKS: &str = "locks";
const WORK: &str = "work";
const INCREMENTAL: &str = "incremental";
const SWEPT: &str = "swept";
const EXECUTABLE: &str = "x";
const READ_ONLY: u32 = 0o444;
const READ_ONLY_EXECUTABLE: u32 = 0o555;

const PRESENT_LIMIT: u64 = 64 << 20;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const KEPT_BYTES: u64 = 64 << 30;
const IN_USE: Duration = Duration::from_secs(60 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Realm {
    Local,
    Remote,
}

impl Realm {
    fn folder(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Remote => "remote",
        }
    }
}

#[derive(Debug)]
pub struct Store {
    root: PathBuf,
    realm: Realm,
    present: Mutex<HashSet<Digest>>,
}

#[derive(Debug)]
pub(crate) struct Lock(#[expect(dead_code, reason = "closing the file releases the lock")] Handle);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub bytes: u64,
    pub unused: Duration,
}

impl Limits {
    pub const DAILY: Self = Self {
        bytes: KEPT_BYTES,
        unused: Duration::from_secs(14 * 24 * 60 * 60),
    };

    pub const RECENT: Self = Self {
        bytes: KEPT_BYTES,
        unused: DAY,
    };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Swept {
    pub files: u64,
    pub bytes: u64,
}

impl Store {
    pub fn open(root: &Path, realm: Realm) -> Result<Self> {
        for folder in [
            BLOBS,
            PLANS,
            PASSED,
            DOWNLOADS,
            LOCKS,
            WORK,
            INCREMENTAL,
            realm.folder(),
        ] {
            make_folder(&root.join(folder))?;
        }
        let store = Self {
            root: root.to_owned(),
            realm,
            present: Mutex::default(),
        };
        if realm == Realm::Remote {
            *store.present() = store.read_present()?;
        }
        Ok(store)
    }

    pub(crate) fn blob_path(&self, file: &File) -> PathBuf {
        let hash = file.digest.hash();
        let folder = self.root.join(BLOBS).join(&hash[..2]);
        match file.executable {
            true => folder.join(format!("{hash}.{EXECUTABLE}")),
            false => folder.join(hash),
        }
    }

    pub fn has(&self, file: &File) -> bool {
        std::fs::metadata(self.blob_path(file))
            .is_ok_and(|metadata| metadata.len() == file.digest.size)
    }

    pub fn read(&self, digest: &Digest) -> Option<Vec<u8>> {
        let bytes = std::fs::read(self.blob_path(&File::plain(*digest))).ok()?;
        (bytes.len() as u64 == digest.size).then_some(bytes)
    }

    pub fn write(&self, bytes: &[u8]) -> Result<Digest> {
        let digest = Digest::of(bytes);
        self.keep(&File::plain(digest), bytes)?;
        Ok(digest)
    }

    pub(crate) fn keep(&self, file: &File, bytes: &[u8]) -> Result<()> {
        if self.renew(file) {
            return Ok(());
        }
        self.place_new(&self.blob_path(file), file.executable, |target| {
            target.write_all(bytes)?;
            Ok(())
        })
    }

    pub(crate) fn take_in(&self, file: &File, source: &Source) -> Result<()> {
        if self.renew(file) {
            return Ok(());
        }
        match source {
            Source::Bytes(bytes) => self.keep(file, bytes),
            Source::File(path) => {
                self.place_new(&self.blob_path(file), file.executable, |target| {
                    clone_into(path, target)?;
                    target.rewind()?;
                    if Digest::of_reader(target)? != file.digest {
                        bail!("{} changed during the build", path.display());
                    }
                    Ok(())
                })
            }
        }
    }

    pub(crate) fn adopt(&self, path: &Path, executable: bool) -> Result<File> {
        let file = File {
            digest: Digest::of_file(path)?,
            executable,
        };
        if !self.renew(&file) {
            let place = self.blob_path(&file);
            self.place_new(&place, executable, |target| clone_into(path, target))?;
        }
        Ok(file)
    }

    pub(crate) fn lend(&self, file: &File, target: &Path) -> Result<()> {
        let kept = self.blob_path(file);
        let source =
            Handle::open(&kept).with_context(|| format!("failed to read {}", kept.display()))?;
        let copy = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode(file.executable))
            .open(target)
            .with_context(|| format!("failed to create {}", target.display()))?;
        if ioctl_ficlone(&copy, &source).is_ok() {
            return Ok(());
        }
        remove(target)?;
        std::fs::hard_link(&kept, target)
            .or_else(|_| std::fs::copy(&kept, target).map(drop))
            .with_context(|| format!("failed to place {}", target.display()))
    }

    fn renew(&self, file: &File) -> bool {
        let kept = self.has(file);
        if kept {
            touch(&self.blob_path(file));
        }
        kept
    }

    pub fn copy_out(&self, file: &File, path: &Path) -> Result<()> {
        let folder = path
            .parent()
            .with_context(|| format!("{} has no folder", path.display()))?;
        make_folder(folder)?;
        let mut staged = tempfile::NamedTempFile::new_in(folder)
            .with_context(|| format!("failed to write in {}", folder.display()))?;
        clone_into(&self.blob_path(file), staged.as_file_mut())
            .with_context(|| format!("failed to copy {}", file.digest))?;
        let mode = match file.executable {
            true => 0o755,
            false => 0o644,
        };
        staged
            .as_file()
            .set_permissions(Permissions::from_mode(mode))?;
        staged
            .persist(path)
            .with_context(|| format!("failed to write {}", path.display()))?;
        Ok(())
    }

    fn place_new(
        &self,
        path: &Path,
        executable: bool,
        fill: impl FnOnce(&mut Handle) -> Result<()>,
    ) -> Result<()> {
        let folder = path.parent().context("blobs lie in folders")?;
        make_folder(folder)?;
        let mut staged = tempfile::NamedTempFile::new_in(folder)
            .with_context(|| format!("failed to write in {}", folder.display()))?;
        fill(staged.as_file_mut())?;
        staged
            .as_file()
            .set_permissions(Permissions::from_mode(mode(executable)))?;
        staged
            .persist(path)
            .with_context(|| format!("failed to write {}", path.display()))?;
        Ok(())
    }

    fn result_path(&self, action: &Digest) -> PathBuf {
        let hash = action.hash();
        self.root
            .join(self.realm.folder())
            .join(&hash[..2])
            .join(hash)
    }

    pub(crate) fn result(&self, action: &Digest) -> Option<reapi::ActionResult> {
        let path = self.result_path(action);
        let result = reapi::ActionResult::decode(std::fs::read(&path).ok()?.as_slice()).ok()?;
        touch(&path);
        Some(result)
    }

    pub(crate) fn remember(&self, action: &Digest, result: &reapi::ActionResult) -> Result<()> {
        write_whole(&self.result_path(action), &result.encode_to_vec())
    }

    pub(crate) fn holds(&self, result: &reapi::ActionResult) -> bool {
        self.referenced(result).iter().all(|file| self.has(file))
    }

    pub(crate) fn downloaded(&self, sha256: &str) -> Option<Digest> {
        let path = self.root.join(DOWNLOADS).join(sha256);
        let size = std::fs::read_to_string(&path).ok()?.parse().ok()?;
        touch(&path);
        Digest::parse(sha256, size)
    }

    pub(crate) fn remember_download(&self, digest: &Digest) -> Result<()> {
        write_whole(
            &self.root.join(DOWNLOADS).join(digest.hash()),
            digest.size.to_string().as_bytes(),
        )
    }

    pub(crate) fn passed(&self, action: &Digest) -> Vec<String> {
        std::fs::read_to_string(self.root.join(PASSED).join(action.hash()))
            .map(|text| text.lines().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    pub(crate) fn remember_passed(&self, action: &Digest, tests: &[String]) -> Result<()> {
        write_whole(
            &self.root.join(PASSED).join(action.hash()),
            tests.join("\n").as_bytes(),
        )
    }

    pub(crate) fn plan(&self, key: &str) -> Option<Vec<u8>> {
        let path = self.root.join(PLANS).join(key);
        let bytes = std::fs::read(&path).ok()?;
        touch(&path);
        Some(bytes)
    }

    pub(crate) fn remember_plan(&self, key: &str, plan: &[u8]) -> Result<()> {
        write_whole(&self.root.join(PLANS).join(key), plan)
    }

    pub(crate) fn is_present(&self, digest: &Digest) -> bool {
        self.present().contains(digest)
    }

    pub(crate) fn remember_present(&self, digests: &[Digest]) -> Result<()> {
        let mut present = self.present();
        let new: Vec<u8> = digests
            .iter()
            .filter(|digest| present.insert(**digest))
            .flat_map(|digest| digest.to_bytes())
            .collect();
        if new.is_empty() {
            return Ok(());
        }
        let path = self.root.join(PRESENT);
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .and_then(|mut file| file.write_all(&new))
            .with_context(|| format!("failed to append to {}", path.display()))
    }

    pub(crate) fn forget_remote(&self) -> Result<()> {
        self.present().clear();
        remove(&self.root.join(PRESENT))?;
        let forgotten = self.work_folder()?;
        let results = self.root.join(Realm::Remote.folder());
        std::fs::rename(&results, forgotten.path())
            .with_context(|| format!("failed to forget {}", results.display()))?;
        make_folder(&results)
    }

    fn read_present(&self) -> Result<HashSet<Digest>> {
        let path = self.root.join(PRESENT);
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(HashSet::new()),
            Err(error) => {
                return Err(error).with_context(|| format!("failed to read {}", path.display()));
            }
        };
        if bytes.len() as u64 > PRESENT_LIMIT {
            remove(&path)?;
            return Ok(HashSet::new());
        }
        let (records, _) = bytes.as_chunks::<{ Digest::BYTES }>();
        Ok(records.iter().map(Digest::from_bytes).collect())
    }

    fn present(&self) -> std::sync::MutexGuard<'_, HashSet<Digest>> {
        self.present
            .lock()
            .expect("no holder of the present set's lock panics")
    }

    pub(crate) fn lock(&self, action: &Digest) -> Result<Lock> {
        let file = self.lock_file(action)?;
        flock(&file, FlockOperation::LockExclusive)
            .with_context(|| format!("failed to lock the result of {action}"))?;
        Ok(Lock(file))
    }

    pub(crate) fn try_lock(&self, action: &Digest) -> Result<Option<Lock>> {
        let file = self.lock_file(action)?;
        match flock(&file, FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => Ok(Some(Lock(file))),
            Err(Errno::WOULDBLOCK) => Ok(None),
            Err(error) => {
                Err(error).with_context(|| format!("failed to lock the result of {action}"))
            }
        }
    }

    fn lock_file(&self, action: &Digest) -> Result<Handle> {
        let path = self.root.join(LOCKS).join(action.hash());
        OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .with_context(|| format!("failed to open {}", path.display()))
    }

    pub(crate) fn work_folder(&self) -> Result<tempfile::TempDir> {
        let folder = self.root.join(WORK);
        tempfile::tempdir_in(&folder)
            .with_context(|| format!("failed to make a folder in {}", folder.display()))
    }

    pub(crate) fn incremental(&self, worktree: &Path, unit: &str) -> Result<PathBuf> {
        let states = self.root.join(INCREMENTAL);
        let tree = blake3::hash(worktree.as_os_str().as_encoded_bytes()).to_hex();
        let own = states.join(&tree[..16]).join(unit);
        if own.is_dir() {
            touch(&own);
            return Ok(own);
        }
        let donor = std::fs::read_dir(&states)
            .with_context(|| format!("failed to read {}", states.display()))?
            .filter_map(|entry| {
                let state = entry.ok()?.path().join(unit);
                let used = std::fs::metadata(&state).ok()?.modified().ok()?;
                Some((used, state))
            })
            .max();
        let seeded = self.work_folder()?;
        let seed = seeded.path().join(unit);
        let copied = donor.is_some_and(|(_, donor)| clone_folder(&donor, &seed).is_ok());
        if !copied {
            remove(&seed)?;
            make_folder(&seed)?;
        }
        make_folder(&states.join(&tree[..16]))?;
        match std::fs::rename(&seed, &own) {
            Err(_) if own.is_dir() => Ok(own),
            renamed => renamed
                .map(|()| own)
                .with_context(|| format!("failed to seed the incremental state of {unit}")),
        }
    }

    pub fn sweep_daily(&self) -> Result<Option<Swept>> {
        let stamp = self.root.join(SWEPT);
        if age(&stamp).is_some_and(|age| age < DAY) {
            return Ok(None);
        }
        write_whole(&stamp, &[])?;
        self.sweep(Limits::DAILY).map(Some)
    }

    pub fn sweep(&self, limits: Limits) -> Result<Swept> {
        let mut results = Vec::new();
        for realm in [Realm::Local, Realm::Remote] {
            for path in files_under(&self.root.join(realm.folder()))? {
                if let Some(age) = age(&path) {
                    results.push((age, realm, path));
                }
            }
        }
        results.sort();
        let mut swept = Swept::default();
        let mut used = self.sweep_downloads(limits, &mut swept)?;
        let mut total = used.iter().map(|file| file.digest.size).sum::<u64>();
        for (age, realm, path) in results {
            let referenced = std::fs::read(&path)
                .ok()
                .and_then(|bytes| reapi::ActionResult::decode(bytes.as_slice()).ok())
                .map(|result| self.referenced(&result))
                .unwrap_or_default();
            let new: u64 = referenced
                .iter()
                .filter(|file| !used.contains(*file) && self.has(file))
                .map(|file| file.digest.size)
                .sum();
            let fits = realm == Realm::Remote || total + new <= limits.bytes;
            if age > limits.unused || !fits {
                swept.discard(&path)?;
                continue;
            }
            total += new;
            used.extend(referenced);
        }
        let used: HashSet<PathBuf> = used.iter().map(|file| self.blob_path(file)).collect();
        for path in files_under(&self.root.join(BLOBS))? {
            let Ok(metadata) = std::fs::metadata(&path) else {
                continue;
            };
            let changed =
                SystemTime::UNIX_EPOCH + Duration::from_secs(metadata.ctime().max(0) as u64);
            let idle = changed.elapsed().unwrap_or_default();
            if !used.contains(&path) && idle > IN_USE {
                swept.discard(&path)?;
            }
        }
        for folder in [PLANS, PASSED, LOCKS] {
            for path in files_under(&self.root.join(folder))? {
                if age(&path).is_some_and(|age| age > limits.unused) {
                    swept.discard(&path)?;
                }
            }
        }
        for tree in folders_in(&self.root.join(INCREMENTAL))? {
            for state in folders_in(&tree)? {
                if age(&state).is_some_and(|age| age > limits.unused) {
                    swept.discard_folder(&state)?;
                }
            }
        }
        for folder in folders_in(&self.root.join(WORK))? {
            if age(&folder).is_some_and(|age| age > DAY) {
                swept.discard_folder(&folder)?;
            }
        }
        Ok(swept)
    }

    fn sweep_downloads(&self, limits: Limits, swept: &mut Swept) -> Result<HashSet<File>> {
        let mut used = HashSet::new();
        for path in files_under(&self.root.join(DOWNLOADS))? {
            let digest = path
                .file_name()
                .and_then(|name| name.to_str())
                .zip(std::fs::read_to_string(&path).ok())
                .and_then(|(sha256, size)| Digest::parse(sha256, size.parse().ok()?));
            match digest.filter(|_| age(&path).is_some_and(|age| age <= limits.unused)) {
                Some(digest) => {
                    used.insert(File::plain(digest));
                }
                None => swept.discard(&path)?,
            }
        }
        used.retain(|file| self.has(file));
        Ok(used)
    }

    fn referenced(&self, result: &reapi::ActionResult) -> HashSet<File> {
        let mut found = HashSet::new();
        let mut add = |digest: Option<&reapi::Digest>, executable| {
            let digest = Digest::from_message(digest?).ok()?;
            found.insert(File { digest, executable });
            Some(digest)
        };
        add(result.stdout_digest.as_ref(), false);
        add(result.stderr_digest.as_ref(), false);
        for file in &result.output_files {
            add(file.digest.as_ref(), file.is_executable);
        }
        for folder in &result.output_directories {
            let Some(tree) = add(folder.tree_digest.as_ref(), false) else {
                continue;
            };
            let Some(tree) = self
                .read(&tree)
                .and_then(|bytes| reapi::Tree::decode(bytes.as_slice()).ok())
            else {
                continue;
            };
            for directory in tree.root.iter().chain(&tree.children) {
                for file in &directory.files {
                    add(file.digest.as_ref(), file.is_executable);
                }
            }
        }
        found
    }
}

impl Swept {
    fn discard(&mut self, path: &Path) -> Result<()> {
        let size = std::fs::metadata(path).map_or(0, |metadata| metadata.len());
        remove(path)?;
        self.files += 1;
        self.bytes += size;
        Ok(())
    }

    fn discard_folder(&mut self, folder: &Path) -> Result<()> {
        for path in files_under(folder)? {
            self.discard(&path)?;
        }
        remove(folder)
    }
}

pub(crate) fn make_folder(path: &Path) -> Result<()> {
    std::fs::create_dir_all(path).with_context(|| format!("failed to create {}", path.display()))
}

pub(crate) fn remove(path: &Path) -> Result<()> {
    let removed = match path.is_dir() && !path.is_symlink() {
        true => std::fs::remove_dir_all(path),
        false => std::fs::remove_file(path),
    };
    match removed {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(error).with_context(|| format!("failed to remove {}", path.display()))
        }
        _ => Ok(()),
    }
}

fn write_whole(path: &Path, bytes: &[u8]) -> Result<()> {
    let folder = path.parent().context("written files lie in folders")?;
    make_folder(folder)?;
    let mut staged = tempfile::NamedTempFile::new_in(folder)
        .with_context(|| format!("failed to write in {}", folder.display()))?;
    staged.write_all(bytes)?;
    staged
        .persist(path)
        .with_context(|| format!("failed to write {}", path.display()))?;
    Ok(())
}

fn clone_into(source: &Path, target: &mut Handle) -> Result<()> {
    let mut source_file =
        Handle::open(source).with_context(|| format!("failed to read {}", source.display()))?;
    if ioctl_ficlone(&*target, &source_file).is_ok() {
        return Ok(());
    }
    std::io::copy(&mut source_file, target)
        .with_context(|| format!("failed to copy {}", source.display()))?;
    Ok(())
}

fn clone_folder(source: &Path, target: &Path) -> Result<()> {
    make_folder(target)?;
    let listing = std::fs::read_dir(source)
        .with_context(|| format!("failed to read {}", source.display()))?;
    for entry in listing {
        let entry = entry.with_context(|| format!("failed to read {}", source.display()))?;
        let copy = target.join(entry.file_name());
        if entry.path().is_dir() {
            clone_folder(&entry.path(), &copy)?;
        } else {
            let mut file = Handle::create(&copy)
                .with_context(|| format!("failed to create {}", copy.display()))?;
            clone_into(&entry.path(), &mut file)?;
        }
    }
    Ok(())
}

fn mode(executable: bool) -> u32 {
    match executable {
        true => READ_ONLY_EXECUTABLE,
        false => READ_ONLY,
    }
}

fn touch(path: &Path) {
    let now = SystemTime::now();
    if let Ok(file) = Handle::open(path) {
        let _ = file.set_modified(now);
    }
}

fn age(path: &Path) -> Option<Duration> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(modified.elapsed().unwrap_or_default())
}

fn entries(folder: &Path) -> Result<Vec<PathBuf>> {
    match std::fs::read_dir(folder) {
        Ok(listing) => Ok(listing
            .filter_map(|entry| Some(entry.ok()?.path()))
            .collect()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error).with_context(|| format!("failed to read {}", folder.display())),
    }
}

fn folders_in(folder: &Path) -> Result<Vec<PathBuf>> {
    Ok(entries(folder)?
        .into_iter()
        .filter(|path| path.is_dir())
        .collect())
}

fn files_under(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for path in entries(&folder)? {
            match path.is_dir() && !path.is_symlink() {
                true => folders.push(path),
                false => found.push(path),
            }
        }
    }
    Ok(found)
}
