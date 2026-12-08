use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use files_drives::{Access, Attachment, Disk, FormatRequest, Target};
use files_format::{FileSystem, Scheme};
use futures_util::{Stream, StreamExt, stream};
use rikka_worker::{Observable, Stop, Worker};

use crate::backup;
use crate::disks::Disks;
use crate::error::Error;
use crate::image::{BackupFormat, Image, Method};
use crate::raw;
use crate::source::Source;
use crate::status::{Cancel, Phase, Reporter, Status};
use crate::tree;

const THREAD_NAME: &str = "rikka-files-media";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    Write {
        image: Image,
        disk: Disk,
        verify: bool,
    },
    Backup {
        disk: Disk,
        to: PathBuf,
        format: BackupFormat,
        overwrite: bool,
    },
}

pub struct Job {
    status: Observable<Status>,
    cancel: Cancel,
    _worker: Option<Worker<Cancel>>,
}

impl Job {
    #[must_use]
    pub fn start(order: Order, disks: Arc<dyn Disks>) -> Job {
        let status = Observable::new(Status::starting());
        let cancel = Cancel::default();
        let mut reporter = Reporter::new(status.clone(), cancel.clone());
        let worker = Worker::spawn(THREAD_NAME, cancel.clone(), move || {
            Ok::<_, Infallible>(move || {
                let result = run(&order, disks.as_ref(), &mut reporter);
                reporter.finish(result);
            })
        });
        let worker = match worker {
            Ok(worker) => Some(worker),
            Err(error) => {
                let mut reporter = Reporter::new(status.clone(), cancel.clone());
                reporter.finish(Err(Error::Start(error.to_string())));
                None
            }
        };
        Job {
            status,
            cancel,
            _worker: worker,
        }
    }

    #[must_use]
    pub fn status(&self) -> Status {
        self.status.get()
    }

    pub fn updates(&self) -> impl Stream<Item = Status> + Send + 'static + use<> {
        let changes = self.status.changes();
        stream::once(std::future::ready(self.status.get())).chain(changes)
    }

    pub fn cancel(&self) {
        self.cancel.stop();
    }
}

impl std::fmt::Debug for Job {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Job")
            .field("status", &self.status.get())
            .finish_non_exhaustive()
    }
}

fn run(order: &Order, disks: &dyn Disks, reporter: &mut Reporter) -> Result<(), Error> {
    match order {
        Order::Write {
            image,
            disk,
            verify,
        } => match image.method() {
            Method::Raw => write_raw(disks, image, disk, *verify, reporter),
            Method::Extract => extract(disks, image, disk, *verify, reporter),
        },
        Order::Backup {
            disk,
            to,
            format,
            overwrite,
        } => {
            reporter.phase(Phase::Preparing, None);
            disks.release(&disk.id)?;
            let mut device = disks.open_device(&disk.id, Access::Read)?;
            backup::backup(&mut device, to, *format, *overwrite, reporter)
        }
    }
}

fn write_raw(
    disks: &dyn Disks,
    image: &Image,
    disk: &Disk,
    verify: bool,
    reporter: &mut Reporter,
) -> Result<(), Error> {
    reporter.phase(Phase::Preparing, None);
    fits(image.content_size(), disk)?;
    let mut source = Source::open(image)?;
    disks.release(&disk.id)?;
    let mut device = disks.open_device(&disk.id, Access::ReadWrite)?;
    let written = raw::write(&mut source, &mut device, reporter)?;
    if verify {
        raw::verify(&mut device, &written, reporter)?;
    }
    drop(device);
    if let Err(error) = disks.rescan(&disk.id) {
        tracing::warn!(%error, "failed to rescan the written drive");
    }
    Ok(())
}

fn extract(
    disks: &dyn Disks,
    image: &Image,
    disk: &Disk,
    verify: bool,
    reporter: &mut Reporter,
) -> Result<(), Error> {
    reporter.phase(Phase::Preparing, None);
    fits(image.content_size(), disk)?;
    let attached = Attached::new(disks, &image.path)?;
    let source = disks.mount(&attached.attachment.volume)?;
    let plan = tree::plan(&source)?;
    fits(Some(plan.bytes), disk)?;
    let label = disks
        .label(&attached.attachment.volume)?
        .or_else(|| image.label.clone())
        .map(|label| FileSystem::Fat32.fit_label(&label))
        .unwrap_or_default();

    reporter.phase(Phase::Formatting, None);
    let volume = disks.format(&FormatRequest {
        target: Target::Disk {
            id: disk.id.clone(),
            scheme: Scheme::Gpt,
        },
        filesystem: FileSystem::Fat32,
        label,
        cluster: FileSystem::Fat32.default_cluster(disk.size, disk.sector),
        sector: disk.sector,
        erase: false,
    })?;
    let target = disks.mount(&volume)?;
    let copied = tree::copy(&plan, &source, &target, reporter)?;

    reporter.phase(Phase::Syncing, None);
    sync_filesystem(&target)?;
    if verify {
        disks.unmount(&volume)?;
        let target = disks.mount(&volume)?;
        tree::verify(&copied, &target, reporter)?;
    }
    Ok(())
}

fn fits(size: Option<u64>, disk: &Disk) -> Result<(), Error> {
    match size {
        Some(image) if image > disk.size => Err(Error::TooLarge {
            image,
            capacity: disk.size,
        }),
        _ => Ok(()),
    }
}

fn sync_filesystem(root: &Path) -> Result<(), Error> {
    let folder = std::fs::File::open(root).map_err(|error| Error::Write(error.to_string()))?;
    rustix::fs::syncfs(&folder).map_err(|error| Error::Write(error.to_string()))
}

struct Attached<'a> {
    disks: &'a dyn Disks,
    attachment: Attachment,
}

impl<'a> Attached<'a> {
    fn new(disks: &'a dyn Disks, path: &Path) -> Result<Attached<'a>, Error> {
        Ok(Attached {
            disks,
            attachment: disks.attach_image(path)?,
        })
    }
}

impl Drop for Attached<'_> {
    fn drop(&mut self) {
        if !self.attachment.created {
            return;
        }
        if let Err(error) = self.disks.detach_image(&self.attachment.volume) {
            tracing::warn!(%error, "failed to detach the image");
        }
    }
}
