use std::convert::Infallible;
use std::fs::{self, File};
use std::path::Path;
use std::sync::Arc;

use futures_util::{Stream, StreamExt, stream};
use rikka_nt_home::{Base, Bases, Manifest};
use rikka_sync::Mutex;
use rikka_wim::{ImageDescription, Wim, WindowsDescription};
use rikka_worker::{Observable, Worker};
use rustix::fs::{FlockOperation, XattrFlags, flock, statvfs, syncfs};

use crate::error::{At, Error, Result};
use crate::plan::Plan;
use crate::progress::{Cancel, Outcome, Progress, Status};
use crate::release::Release;
use crate::remote::Remote;
use crate::selection::Selection;
use crate::writer::Writer;

const THREAD_NAME: &str = "rikka-nt-setup";

/// What to install, and where.
#[derive(Clone, Debug)]
pub struct Order {
    pub release: Release,
    pub bases: Bases,
}

/// An installation on its way. It ends when this is dropped, and what it wrote
/// spares the next one work.
#[derive(Debug)]
pub struct Job {
    status: Observable<Status>,
    worker: Option<Worker<Cancel>>,
}

impl Job {
    #[must_use]
    pub fn start(order: Order) -> Self {
        let status = Observable::new(Status::FIRST);
        let cancel = Cancel::default();
        let progress = Progress::new(status.clone(), cancel.clone());
        let worker = Worker::spawn(THREAD_NAME, cancel, move || {
            Ok::<_, Infallible>(move || {
                progress.finish(match install(&order, &progress) {
                    Ok(base) => Outcome::Finished(base),
                    Err(error) => Outcome::Failed(Arc::new(error)),
                });
            })
        });
        let worker = worker
            .inspect_err(|error| tracing::error!(%error, "failed to start installation"))
            .ok();
        if worker.is_none() {
            status.modify(|status| {
                status.outcome = Some(Outcome::Failed(Arc::new(Error::Cancelled)));
                true
            });
        }
        Self { status, worker }
    }

    #[must_use]
    pub fn status(&self) -> Status {
        self.status.get()
    }

    /// How it stands now, and then every change of that.
    pub fn updates(&self) -> impl Stream<Item = Status> + Send + 'static + use<> {
        let changes = self.status.changes();
        stream::once(std::future::ready(self.status.get())).chain(changes)
    }

    pub fn cancel(&self) {
        if let Some(worker) = &self.worker {
            worker.stop();
        }
    }
}

fn manifest(image: &ImageDescription, windows: &WindowsDescription, plan: &Plan) -> Manifest {
    Manifest {
        name: image.name.clone(),
        edition: windows.edition.clone(),
        language: windows.language.clone(),
        build: windows.build,
        revision: windows.revision,
        bytes: plan.bytes,
    }
}

fn check_space(folder: &Path, plan: &Plan) -> Result<()> {
    const MARGIN: u64 = 512 << 20;
    let volume = statvfs(folder).at(folder)?;
    let free = volume.f_bavail * volume.f_frsize;
    let present = plan.present_bytes(&folder.join(Bases::DRIVE));
    let needed = plan.bytes - present + MARGIN;
    if needed > free {
        return Err(Error::Space { needed, free });
    }
    Ok(())
}

fn compress_below(folder: &Path) {
    let compressed =
        rustix::fs::setxattr(folder, "btrfs.compression", b"zstd", XattrFlags::empty());
    if let Err(error) = compressed {
        tracing::debug!(%error, "files are not compressed");
    }
}

fn install(order: &Order, progress: &Progress) -> Result<String> {
    const EDITION: &str = "Professional";
    let wim = Wim::open(Remote::new(&order.release, progress.cancel_token())?)?;
    let digest = wim
        .index_digest()
        .into_iter()
        .map(|byte| format!("{byte:02x}"));
    if digest.collect::<String>() != order.release.index {
        return Err(Error::Changed);
    }
    let (image, windows) = wim
        .descriptions()
        .iter()
        .filter_map(|image| Some((image, image.windows.as_ref()?)))
        .find(|(_, windows)| windows.edition == EDITION)
        .ok_or(Error::NoEdition)?;
    let selection = Selection::new(&windows.language);
    let plan = Plan::new(wim.image(image.index)?, &wim, &selection)?;
    progress.check()?;
    let manifest = manifest(image, windows, &plan);
    let id = manifest.id();
    let known = order.bases.get(&id).ok();
    if known.as_ref().is_some_and(Base::is_complete) {
        return Err(Error::Installed);
    }
    let is_known = known.is_some();
    let folder = known.map_or_else(|| order.bases.staging(&id), |base| base.folder);
    fs::create_dir_all(&folder).at(&folder)?;
    let lock_path = folder.join("lock");
    let lock = File::create(&lock_path).at(&lock_path)?;
    flock(&lock, FlockOperation::NonBlockingLockExclusive).map_err(|_| Error::Busy)?;
    check_space(&folder, &plan)?;
    let drive = folder.join(Bases::DRIVE);
    if !drive.exists() {
        fs::create_dir(&drive).at(&drive)?;
        compress_below(&drive);
    }
    progress.begin_copying(plan.bytes);
    let writer = Writer {
        drive: &drive,
        wim: &wim,
        progress,
        small: Mutex::default(),
    };
    writer.write(&plan)?;
    progress.begin_finishing();
    let descriptors = folder.join(Bases::DESCRIPTORS);
    plan.descriptors.save(&descriptors).at(&descriptors)?;
    syncfs(&lock).at(&folder)?;
    progress.check()?;
    fs::remove_file(&lock_path).at(&lock_path)?;
    if is_known {
        order.bases.complete(&id, &manifest)?;
    } else {
        order.bases.adopt(&id, &manifest)?;
    }
    Ok(id)
}
