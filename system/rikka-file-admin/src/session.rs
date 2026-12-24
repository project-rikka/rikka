use std::collections::HashMap;
use std::io;
use std::os::fd::{AsFd as _, OwnedFd};
use std::path::{Path, PathBuf};

use rikka_file_admin_protocol::{EntryRecord, Refusal, TimeRecord, path_from_bytes, path_to_bytes};
use rikka_file_operations::{Attributes, Error, Local, Store as _};
use rikka_fs::{Replace, Staged};
use rikka_sync::Mutex;
use rustix::fs::{FileType, Mode, OFlags};
use zbus::interface;
use zbus::message::Header;
use zbus::names::OwnedUniqueName;
use zbus::object_server::ObjectServer;
use zbus::{self, OwnedObjectPath};

use crate::sessions::Sessions;

const MAX_DRAFTS: usize = 1024;

#[derive(Debug)]
pub(crate) struct Session {
    owner: OwnedUniqueName,
    path: OwnedObjectPath,
    sessions: Sessions,
    drafts: Mutex<Drafts>,
}

#[derive(Debug, Default)]
struct Drafts {
    next: u64,
    reserved: usize,
    staged: HashMap<u64, Staged>,
}

struct Reservation<'a> {
    drafts: &'a Mutex<Drafts>,
    held: bool,
}

impl<'a> Reservation<'a> {
    fn take(drafts: &'a Mutex<Drafts>) -> Result<Self, Refusal> {
        let mut locked = drafts.lock();
        if locked.staged.len() + locked.reserved >= MAX_DRAFTS {
            return Err(Refusal::Failed(format!(
                "a session holds at most {MAX_DRAFTS} drafts"
            )));
        }
        locked.reserved += 1;
        Ok(Self { drafts, held: true })
    }

    fn fulfil(mut self, staged: Staged) -> u64 {
        let mut drafts = self.drafts.lock();
        drafts.reserved -= 1;
        self.held = false;
        let token = drafts.next;
        drafts.next += 1;
        drafts.staged.insert(token, staged);
        token
    }
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        if self.held {
            self.drafts.lock().reserved -= 1;
        }
    }
}

impl Session {
    pub(crate) fn new(owner: OwnedUniqueName, path: OwnedObjectPath, sessions: Sessions) -> Self {
        Self {
            owner,
            path,
            sessions,
            drafts: Mutex::default(),
        }
    }

    fn check_caller(&self, header: &Header<'_>) -> Result<(), Refusal> {
        match header.sender() {
            Some(sender) if sender.as_str() == self.owner.as_str() => Ok(()),
            _ => Err(Refusal::Unauthorized(
                "this session belongs to another connection".to_owned(),
            )),
        }
    }

    fn admit(&self, header: &Header<'_>, path: Vec<u8>) -> Result<PathBuf, Refusal> {
        self.check_caller(header)?;
        if path.first() != Some(&b'/') || path.contains(&0) {
            return Err(Refusal::Invalid(format!(
                "not an absolute path: {}",
                String::from_utf8_lossy(&path)
            )));
        }
        Ok(path_from_bytes(path))
    }

    async fn finish(
        &self,
        header: &Header<'_>,
        draft: u64,
        commit: impl FnOnce(Staged) -> io::Result<()> + Send + 'static,
    ) -> Result<(), Refusal> {
        self.check_caller(header)?;
        let staged = self
            .drafts
            .lock()
            .staged
            .remove(&draft)
            .ok_or_else(|| Refusal::Invalid(format!("no draft {draft}")))?;
        zruntime::unblock(move || {
            let target = staged.target().to_path_buf();
            commit(staged).map_err(|error| Refusal::of(Error::from_io(&error, &target)))
        })
        .await
    }
}

#[interface(name = "os.rikka.FileAdmin1.Session")]
impl Session {
    async fn stat(
        &self,
        #[zbus(header)] header: Header<'_>,
        path: Vec<u8>,
    ) -> Result<EntryRecord, Refusal> {
        let path = self.admit(&header, path)?;
        run(move || Local.stat(&path).map(|entry| EntryRecord::from(&entry))).await
    }

    async fn list(
        &self,
        #[zbus(header)] header: Header<'_>,
        path: Vec<u8>,
    ) -> Result<Vec<EntryRecord>, Refusal> {
        let path = self.admit(&header, path)?;
        run(move || {
            Local
                .walk(&path)
                .map(|entries| entries.iter().map(EntryRecord::from).collect())
        })
        .await
    }

    async fn read(
        &self,
        #[zbus(header)] header: Header<'_>,
        path: Vec<u8>,
    ) -> Result<zbus::OwnedFd, Refusal> {
        let path = self.admit(&header, path)?;
        zruntime::unblock(move || {
            open_regular(&path)
                .map(zbus::OwnedFd::from)
                .map_err(Refusal::of)
        })
        .await
    }

    async fn stage(
        &self,
        #[zbus(header)] header: Header<'_>,
        path: Vec<u8>,
        synced: bool,
    ) -> Result<(zbus::OwnedFd, u64), Refusal> {
        let path = self.admit(&header, path)?;
        let reservation = Reservation::take(&self.drafts)?;
        let (staged, fd) = zruntime::unblock(move || {
            stage(&path, synced).map_err(|error| Refusal::of(Error::from_io(&error, &path)))
        })
        .await?;
        let token = reservation.fulfil(staged);
        Ok((zbus::OwnedFd::from(fd), token))
    }

    async fn commit(&self, #[zbus(header)] header: Header<'_>, draft: u64) -> Result<(), Refusal> {
        self.finish(&header, draft, Staged::commit).await
    }

    async fn commit_copy(
        &self,
        #[zbus(header)] header: Header<'_>,
        draft: u64,
        mode: u32,
        modified: TimeRecord,
    ) -> Result<(), Refusal> {
        let attributes = Attributes::new(mode, modified.into());
        self.finish(&header, draft, move |staged| {
            staged.commit_copy(attributes.mode(), attributes.modified())
        })
        .await
    }

    async fn abandon(&self, #[zbus(header)] header: Header<'_>, draft: u64) -> Result<(), Refusal> {
        self.check_caller(&header)?;
        let abandoned = self.drafts.lock().staged.remove(&draft);
        zruntime::unblock(move || drop(abandoned)).await;
        Ok(())
    }

    async fn create_directory(
        &self,
        #[zbus(header)] header: Header<'_>,
        path: Vec<u8>,
    ) -> Result<(), Refusal> {
        let path = self.admit(&header, path)?;
        run(move || Local.create_directory(&path)).await
    }

    async fn create_file(
        &self,
        #[zbus(header)] header: Header<'_>,
        path: Vec<u8>,
    ) -> Result<(), Refusal> {
        let path = self.admit(&header, path)?;
        run(move || Local.create_file(&path)).await
    }

    async fn delete(
        &self,
        #[zbus(header)] header: Header<'_>,
        path: Vec<u8>,
    ) -> Result<(), Refusal> {
        let path = self.admit(&header, path)?;
        run(move || Local.delete(&path)).await
    }

    async fn link(
        &self,
        #[zbus(header)] header: Header<'_>,
        target: Vec<u8>,
        path: Vec<u8>,
    ) -> Result<(), Refusal> {
        let path = self.admit(&header, path)?;
        if target.is_empty() || target.contains(&0) {
            return Err(Refusal::Invalid("not a link target".to_owned()));
        }
        let target = path_from_bytes(target);
        run(move || Local.link(&target, &path)).await
    }

    async fn rename(
        &self,
        #[zbus(header)] header: Header<'_>,
        path: Vec<u8>,
        name: String,
    ) -> Result<Vec<u8>, Refusal> {
        let path = self.admit(&header, path)?;
        run(move || {
            Local
                .rename(&path, &name)
                .map(|renamed| path_to_bytes(&renamed))
        })
        .await
    }

    #[zbus(name = "Move")]
    async fn move_to(
        &self,
        #[zbus(header)] header: Header<'_>,
        from: Vec<u8>,
        to: Vec<u8>,
    ) -> Result<(), Refusal> {
        let from = self.admit(&header, from)?;
        let to = self.admit(&header, to)?;
        run(move || Local.rename_across(&from, &to)).await
    }

    async fn can_move(
        &self,
        #[zbus(header)] header: Header<'_>,
        from: Vec<u8>,
        to: Vec<u8>,
    ) -> Result<bool, Refusal> {
        let from = self.admit(&header, from)?;
        let to = self.admit(&header, to)?;
        Ok(zruntime::unblock(move || Local.can_rename_across(&from, &to)).await)
    }

    async fn set_attributes(
        &self,
        #[zbus(header)] header: Header<'_>,
        path: Vec<u8>,
        mode: u32,
        modified: TimeRecord,
    ) -> Result<(), Refusal> {
        let path = self.admit(&header, path)?;
        let attributes = Attributes::new(mode, modified.into());
        run(move || Local.set_attributes(&path, attributes)).await
    }

    async fn close(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> Result<(), Refusal> {
        self.check_caller(&header)?;
        self.sessions.release(&self.path);
        server
            .remove::<Session, _>(&self.path)
            .await
            .map(drop)
            .map_err(|error| Refusal::Failed(error.to_string()))
    }
}

async fn run<T: Send + 'static>(
    work: impl FnOnce() -> rikka_file_operations::Result<T, PathBuf> + Send + 'static,
) -> Result<T, Refusal> {
    zruntime::unblock(move || work().map_err(Refusal::of)).await
}

fn open_regular(path: &Path) -> Result<OwnedFd, Error<PathBuf>> {
    let located = |error: io::Error| Error::from_io(&error, &path.to_path_buf());
    let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC;
    let fd = rustix::fs::open(path, flags, Mode::empty()).map_err(|errno| located(errno.into()))?;
    let stat = rustix::fs::fstat(&fd).map_err(|errno| located(errno.into()))?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
        return Err(Error::WrongKind {
            at: path.to_path_buf(),
            expected: rikka_file_operations::Kind::File,
        });
    }
    let blocking =
        rustix::fs::fcntl_getfl(&fd).map_err(|errno| located(errno.into()))? - OFlags::NONBLOCK;
    rustix::fs::fcntl_setfl(&fd, blocking).map_err(|errno| located(errno.into()))?;
    Ok(fd)
}

fn stage(path: &Path, synced: bool) -> io::Result<(Staged, OwnedFd)> {
    let replace = match synced {
        true => Replace::new(path),
        false => Replace::new(path).unsynced(),
    };
    let staged = replace.stage()?;
    let fd = staged.as_fd().try_clone_to_owned()?;
    Ok((staged, fd))
}
