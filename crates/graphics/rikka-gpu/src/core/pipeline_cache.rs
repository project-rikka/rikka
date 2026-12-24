use std::alloc::{GlobalAlloc, Layout, System};
use std::ffi::c_void;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, RwLockWriteGuard};
use std::time::{Duration, Instant};

use ash::vk;
use rikka_sync::{Mutex, RwLock};

use crate::error::{Error, Result};

const HEADER_SIZE: usize = 32;

const SETTLED_SAVES_APART: Duration = Duration::from_secs(30);

const LARGEST_READ: u64 = 512 * 1024 * 1024;
const CACHE_FOLDER: &str = "renderer";
const UNNAMED: &str = "rikka";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Identity {
    vendor_id: u32,
    device_id: u32,
    uuid: [u8; vk::UUID_SIZE],
}

impl Identity {
    fn from_properties(properties: &vk::PhysicalDeviceProperties) -> Self {
        Self {
            vendor_id: properties.vendor_id,
            device_id: properties.device_id,
            uuid: properties.pipeline_cache_uuid,
        }
    }

    fn accepts(&self, data: &[u8]) -> bool {
        if data.len() < HEADER_SIZE {
            return false;
        }
        let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().expect("4 bytes"));
        let header_size = word(0) as usize;
        header_size >= HEADER_SIZE
            && header_size <= data.len()
            && word(4) == vk::PipelineCacheHeaderVersion::ONE.as_raw() as u32
            && word(8) == self.vendor_id
            && word(12) == self.device_id
            && data[16..32] == self.uuid
    }

    fn file_name(&self) -> String {
        format!(
            "pipelines-{:04x}-{:04x}.bin",
            self.vendor_id, self.device_id
        )
    }
}

pub(crate) struct PipelineCache {
    handle: vk::PipelineCache,
    compiler_ran: AtomicBool,
    first_compile: Mutex<()>,
    persisted: Arc<PersistentCache>,
}

pub(crate) struct PersistentCache {
    device: ash::Device,
    handle: vk::PipelineCache,
    path: Option<PathBuf>,
    saved: Mutex<Option<Written>>,
    building: RwLock<()>,
    unfinished_builds: AtomicUsize,
}

#[derive(Clone, Copy, Debug)]
struct Written {
    bytes: usize,
    at: Option<Instant>,
}

impl PipelineCache {
    pub(crate) fn open(
        device: &ash::Device,
        properties: &vk::PhysicalDeviceProperties,
        app_name: &str,
    ) -> Result<Self> {
        let identity = Identity::from_properties(properties);
        let path = cache_directory(app_name).map(|directory| directory.join(identity.file_name()));
        let saved = path.as_deref().and_then(Saved::read).filter(|saved| {
            let accepted = identity.accepts(saved.bytes());
            if !accepted {
                tracing::debug!("ignoring pipeline cache from another driver");
            }
            accepted
        });
        let initial = saved.as_ref().map_or(&[][..], Saved::bytes);

        let info = vk::PipelineCacheCreateInfo::default().initial_data(initial);
        let handle = match unsafe { device.create_pipeline_cache(&info, None) } {
            Ok(handle) => handle,
            Err(err) if !initial.is_empty() => {
                tracing::warn!("driver rejected saved pipeline cache: {err}");
                unsafe {
                    device.create_pipeline_cache(&vk::PipelineCacheCreateInfo::default(), None)?
                }
            }
            Err(err) => return Err(err.into()),
        };
        if !initial.is_empty() {
            tracing::debug!(bytes = initial.len(), "pipeline cache restored");
        }

        Ok(Self {
            handle,
            compiler_ran: AtomicBool::new(false),
            first_compile: Mutex::new(()),
            persisted: Arc::new(PersistentCache {
                device: device.clone(),
                handle,
                path,
                saved: Mutex::new(Some(Written {
                    bytes: initial.len(),
                    at: None,
                })),
                building: RwLock::new(()),
                unfinished_builds: AtomicUsize::new(0),
            }),
        })
    }

    pub(crate) fn handle(&self) -> vk::PipelineCache {
        self.handle
    }

    pub(crate) fn build<T>(
        &self,
        create: impl FnOnce(vk::PipelineCache, &mut vk::PipelineCreationFeedback) -> T,
    ) -> T {
        let _building = self.persisted.building.read();
        let mut feedback = vk::PipelineCreationFeedback::default();
        if self.compiler_ran.load(Ordering::Acquire) {
            return create(self.handle, &mut feedback);
        }
        let _alone = self.first_compile.lock();
        let built = create(self.handle, &mut feedback);
        if !was_cached(feedback) {
            self.compiler_ran.store(true, Ordering::Release);
        }
        built
    }

    pub(crate) fn persisted(&self) -> &Arc<PersistentCache> {
        &self.persisted
    }

    pub(crate) fn save(&self) -> Result<()> {
        self.persisted.save()
    }

    pub(crate) unsafe fn close(&self) {
        let mut saved = self.persisted.saved.lock();
        let idle = self.persisted.building.write();
        if let Err(error) = self.persisted.write(&mut saved, idle) {
            tracing::warn!(%error, "failed to save pipeline cache");
        }
        *saved = None;
        unsafe {
            self.persisted
                .device
                .destroy_pipeline_cache(self.handle, None)
        };
    }
}

impl PersistentCache {
    pub(crate) fn save(&self) -> Result<()> {
        let mut saved = self.saved.lock();
        self.write(&mut saved, self.building.write())
    }

    pub(crate) fn save_if_idle(&self) -> Result<()> {
        self.write_if_idle(&mut self.saved.lock())
    }

    pub(crate) fn build_queued(&self) {
        self.unfinished_builds.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn build_finished(&self) -> Result<()> {
        match self.unfinished_builds.fetch_sub(1, Ordering::Relaxed) {
            1 => self.save_settled(),
            _ => Ok(()),
        }
    }

    fn save_settled(&self) -> Result<()> {
        let mut saved = self.saved.lock();
        let recent = saved
            .and_then(|written| written.at)
            .is_some_and(|at| at.elapsed() < SETTLED_SAVES_APART);
        match recent {
            true => Ok(()),
            false => self.write_if_idle(&mut saved),
        }
    }

    fn write_if_idle(&self, saved: &mut Option<Written>) -> Result<()> {
        match self.building.try_write() {
            Some(idle) => self.write(saved, idle),
            None => Ok(()),
        }
    }

    fn write(&self, saved: &mut Option<Written>, idle: RwLockWriteGuard<'_, ()>) -> Result<()> {
        let (Some(path), Some(written)) = (&self.path, *saved) else {
            return Ok(());
        };
        let Some(data) = self.grown_beyond(written.bytes, idle)? else {
            return Ok(());
        };
        rikka_fs::replace(path, &data).map_err(|source| Error::PipelineCache {
            path: path.clone(),
            source,
        })?;
        *saved = Some(Written {
            bytes: data.len(),
            at: Some(Instant::now()),
        });
        tracing::debug!(bytes = data.len(), path = %path.display(), "pipeline cache saved");
        Ok(())
    }

    fn grown_beyond(
        &self,
        written: usize,
        _idle: RwLockWriteGuard<'_, ()>,
    ) -> Result<Option<Vec<u8>>> {
        if self.size()? <= written {
            return Ok(None);
        }
        Ok(Some(unsafe {
            self.device.get_pipeline_cache_data(self.handle)
        }?))
    }

    fn size(&self) -> Result<usize> {
        let mut size = 0usize;
        unsafe {
            (self.device.fp_v1_0().get_pipeline_cache_data)(
                self.device.handle(),
                self.handle,
                &mut size,
                std::ptr::null_mut::<c_void>(),
            )
        }
        .result()?;
        Ok(size)
    }
}

fn was_cached(feedback: vk::PipelineCreationFeedback) -> bool {
    feedback.flags.contains(
        vk::PipelineCreationFeedbackFlags::VALID
            | vk::PipelineCreationFeedbackFlags::APPLICATION_PIPELINE_CACHE_HIT,
    )
}

fn cache_directory(app_name: &str) -> Option<PathBuf> {
    let paths = rikka_dirs::Paths::resolve().ok()?;
    Some(
        paths
            .cache_dir()
            .join(CACHE_FOLDER)
            .join(folder_name(app_name)),
    )
}

fn folder_name(app_name: &str) -> String {
    let name: String = app_name
        .chars()
        .map(|letter| match letter {
            letter if letter.is_ascii_alphanumeric() => letter,
            '-' | '_' => letter,
            _ => '_',
        })
        .collect();
    match name.is_empty() {
        true => UNNAMED.to_owned(),
        false => name,
    }
}

struct Saved {
    start: NonNull<u8>,
    layout: Layout,
}

impl Saved {
    fn read(path: &Path) -> Option<Saved> {
        let mut file = File::open(path).ok()?;
        let length = file.metadata().ok()?.len();
        if length == 0 || length > LARGEST_READ {
            return None;
        }
        let layout = Layout::array::<u8>(usize::try_from(length).ok()?).ok()?;
        let start = NonNull::new(unsafe { System.alloc_zeroed(layout) })?;
        let mut saved = Saved { start, layout };
        file.read_exact(saved.bytes_mut()).ok()?;
        Some(saved)
    }

    fn bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.start.as_ptr(), self.layout.size()) }
    }

    fn bytes_mut(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.start.as_ptr(), self.layout.size()) }
    }
}

impl Drop for Saved {
    fn drop(&mut self) {
        unsafe { System.dealloc(self.start.as_ptr(), self.layout) };
    }
}
