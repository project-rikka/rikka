use std::collections::HashMap;
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Read};
use std::ops::Range;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rikka_nt_abi::NtStatus;
use rikka_nt_image::{FlatImage, Headers, Image, Machine, Managed, redirected_stub, relocate};
use rikka_nt_image_cache::ImageCache;
use rikka_nt_shared::{Descriptor, Mutex};

use crate::installation::IN_CONTAINER;
use crate::memory::{AddressSpace, Bounds, Kind, Placement, Protect, Source, View};
use crate::shared_data::ENTRY_POINTER;
use crate::{Error, Result};
use rikka_nt_layers::Layers;

const IMAGE_ARENA: Range<u64> = 0x7000_0000_0000..0x7400_0000_0000;
const NARROW_ARENA: Range<u64> = 0x5000_0000..0x7ff0_0000;
const SWITCHER: &str = "wow64cpu.dll";
const FORWARDED: [(&str, &str, &[&str]); 3] = [
    ("ole32.dll", "rikkadrag", &["DoDragDrop"]),
    (
        "advapi32.dll",
        "rikkarestart",
        &[
            "AbortSystemShutdownA",
            "AbortSystemShutdownW",
            "InitiateShutdownA",
            "InitiateShutdownW",
            "InitiateSystemShutdownA",
            "InitiateSystemShutdownExA",
            "InitiateSystemShutdownExW",
            "InitiateSystemShutdownW",
        ],
    ),
    (
        "httpapi.dll",
        "rikkahttp",
        &[
            "HttpAddUrl",
            "HttpAddUrlToUrlGroup",
            "HttpCancelHttpRequest",
            "HttpCloseRequestQueue",
            "HttpCloseServerSession",
            "HttpCloseUrlGroup",
            "HttpCreateHttpHandle",
            "HttpCreateRequestQueue",
            "HttpCreateServerSession",
            "HttpCreateUrlGroup",
            "HttpFlushResponseCache",
            "HttpInitialize",
            "HttpIsFeatureSupported",
            "HttpQueryRequestQueueProperty",
            "HttpQueryServerSessionProperty",
            "HttpQueryUrlGroupProperty",
            "HttpReceiveHttpRequest",
            "HttpReceiveRequestEntityBody",
            "HttpRemoveUrl",
            "HttpRemoveUrlFromUrlGroup",
            "HttpSendHttpResponse",
            "HttpSendResponseEntityBody",
            "HttpSetRequestQueueProperty",
            "HttpSetServerSessionProperty",
            "HttpSetUrlGroupProperty",
            "HttpShutdownRequestQueue",
            "HttpTerminate",
            "HttpWaitForDisconnect",
            "HttpWaitForDisconnectEx",
        ],
    ),
];
const LAYOUT: u32 = 6;
const MOST_CACHED: u64 = 16 << 30;
const MEDIA_CONTROLS: &str = "Windows.Media.MediaControl.dll";
const SLOT_LEN: u64 = 0x1_0000;
const HEADERS_READ: usize = 0x1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Identity {
    device: u64,
    inode: u64,
    len: u64,
    modified: (i64, i64),
}

impl Identity {
    fn of_file(file: &File) -> io::Result<Self> {
        let metadata = file.metadata()?;
        Ok(Self {
            device: metadata.dev(),
            inode: metadata.ino(),
            len: metadata.len(),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
        })
    }

    fn file_name(&self) -> String {
        format!(
            "{:x}-{:x}-{:x}-{:x}.{:x}",
            self.device, self.inode, self.len, self.modified.0, self.modified.1
        )
    }

    fn base(&self, len: u64, arena: Range<u64>) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        let slots = (arena.end - arena.start - len) / SLOT_LEN;
        arena.start + hasher.finish() % slots * SLOT_LEN
    }
}

#[derive(Debug)]
pub(crate) struct LoadedImage {
    file: Descriptor,
    path: PathBuf,
    headers: Headers,
    managed: Option<Managed>,
}

#[derive(Debug)]
pub(crate) struct ImageStore {
    cache: ImageCache,
    layers: Arc<Layers>,
    loaded: Mutex<HashMap<Identity, Arc<LoadedImage>>>,
}

fn is_named(path: &Path, wanted: &str) -> bool {
    path.file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(wanted))
}

fn lay_out(file: &File, identity: &Identity, path: &Path) -> Result<Vec<u8>> {
    let read = |source| Error::Read {
        path: path.to_owned(),
        source,
    };
    let unusable = |source| Error::Image {
        path: path.to_owned(),
        source,
    };
    let mut bytes = Vec::with_capacity(identity.len as usize);
    let mut reader = file;
    reader.read_to_end(&mut bytes).map_err(read)?;
    let mut flat = Image::parse(&bytes)
        .and_then(|image| image.flatten())
        .map_err(unusable)?;
    let is_wide = flat.headers().machine == Machine::X64;
    let is_switcher = is_named(path, SWITCHER);
    if flat.headers().wants_dynamic_base() && flat.headers().is_relocatable() {
        let arena = if is_wide && !is_switcher {
            IMAGE_ARENA
        } else {
            NARROW_ARENA
        };
        let base = identity.base(flat.bytes().len() as u64, arena);
        flat.relocate(base).map_err(unusable)?;
    }
    for (library, to, functions) in FORWARDED {
        if !is_named(path, library) {
            continue;
        }
        for function in functions {
            if let Err(error) = flat.forward(function, &format!("{to}.{function}")) {
                tracing::warn!(library, function, "failed to forward function: {error}");
            }
        }
    }
    if is_switcher {
        adapt_switcher(&mut flat).map_err(unusable)?;
    }
    if is_named(path, MEDIA_CONTROLS) {
        adapt_media_controls(&mut flat).map_err(unusable)?;
    }
    if is_wide {
        for (address, number) in flat.stubs() {
            flat.patch(address, &redirected_stub(number, ENTRY_POINTER))
                .map_err(unusable)?;
        }
    }
    Ok(flat.bytes().to_vec())
}

fn read_managed(flat: &File, place: u32) -> Option<Managed> {
    let mut bytes = [0; Managed::LEN];
    flat.read_exact_at(&mut bytes, place.into()).ok()?;
    Managed::parse(&bytes).ok()
}

fn adapt_switcher(flat: &mut FlatImage) -> rikka_nt_image::Result<()> {
    const LOADS: [u8; 6] = [0x8e, 0xd9, 0x8e, 0xc1, 0x8e, 0xe9];
    const KEPT: usize = 4;
    const NOTHING: [u8; 2] = [0x66, 0x90];
    const CALLS: [u8; 6] = [0x0f, 0x05, 0xc3, 0xcd, 0x2e, 0xc3];
    const CHOICE_LEN: usize = 17;
    const JUMP: [u8; 3] = [0xff, 0x24, 0x25];
    let find = |flat: &FlatImage, wanted: [u8; 6]| {
        let mut windows = flat.bytes().windows(wanted.len());
        windows.position(|bytes| bytes == wanted)
    };
    if let Some(at) = find(flat, LOADS) {
        flat.patch((at + KEPT) as u32, &NOTHING)?;
    }
    if let Some(at) = find(flat, CALLS) {
        let jump = [&JUMP[..], &ENTRY_POINTER.to_le_bytes()].concat();
        flat.patch((at - CHOICE_LEN) as u32, &jump)?;
    }
    Ok(())
}

fn adapt_media_controls(flat: &mut FlatImage) -> rikka_nt_image::Result<()> {
    let name: Vec<u8> = { IN_CONTAINER.encode_utf16() }
        .flat_map(u16::to_le_bytes)
        .collect();
    let mut windows = flat.bytes().windows(name.len());
    if let Some(at) = windows.position(|bytes| bytes == name) {
        const UNKNOWN: [u8; 2] = [b'_', 0];
        flat.patch(at as u32, &UNKNOWN)?;
    }
    Ok(())
}

impl ImageStore {
    pub(crate) fn new(folder: &Path, layers: Arc<Layers>) -> io::Result<Self> {
        Ok(Self {
            cache: ImageCache::open(folder, LAYOUT, MOST_CACHED)?,
            layers,
            loaded: Mutex::default(),
        })
    }

    pub(crate) fn open(&self, path: &Path) -> Result<Arc<LoadedImage>> {
        let read = |source| Error::Read {
            path: path.to_owned(),
            source,
        };
        let file = File::open(self.layers.actual(path)).map_err(read)?;
        let identity = Identity::of_file(&file).map_err(read)?;
        let known = self.loaded.lock().get(&identity).cloned();
        if let Some(image) = known.filter(|image| image.is_there()) {
            return Ok(image);
        }
        let mut name = identity.file_name();
        if is_named(path, MEDIA_CONTROLS) {
            name.push_str("-adapted");
        }
        let stored = self.cache.place(&name);
        let flat = match File::open(&stored) {
            Ok(flat) => {
                self.cache.note_use(&flat);
                flat
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let bytes = lay_out(&file, &identity, path)?;
                let partial = stored.with_added_extension(std::process::id().to_string());
                fs::write(&partial, bytes)?;
                fs::rename(&partial, &stored)?;
                File::open(&stored)?
            }
            Err(error) => return Err(error.into()),
        };
        let mut start = [0; HEADERS_READ];
        let len = flat.read_at(&mut start, 0)?;
        let headers = Headers::parse(&start[..len]).map_err(|source| Error::Image {
            path: path.to_owned(),
            source,
        })?;
        let managed = match Managed::place(&headers) {
            Some(place) => read_managed(&flat, place),
            None => None,
        };
        let image = Arc::new(LoadedImage {
            file: OwnedFd::from(flat).into(),
            path: path.to_owned(),
            headers,
            managed,
        });
        self.loaded.lock().insert(identity, image.clone());
        Ok(image)
    }
}

const PAGE: usize = 0x1000;
const HIGHEST_X86_IMAGE: usize = 0x7ffe_ffff;

impl LoadedImage {
    fn is_there(&self) -> bool {
        self.file.get().is_ok()
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn headers(&self) -> &Headers {
        &self.headers
    }

    pub(crate) fn managed(&self) -> Option<&Managed> {
        self.managed.as_ref()
    }

    pub(crate) fn machine_of_process(&self) -> Machine {
        let machine = self.headers.machine;
        match self.managed {
            Some(managed) if managed.runs_wide(machine) => Machine::X64,
            _ => machine,
        }
    }

    pub(crate) fn read(&self) -> io::Result<Vec<u8>> {
        let mut bytes = vec![0; self.headers.mapped_size()];
        File::from(self.file.get()?.try_clone_to_owned()?).read_exact_at(&mut bytes, 0)?;
        Ok(bytes)
    }

    pub(crate) fn map(&self, memory: &AddressSpace) -> Result<Range<usize>, NtStatus> {
        let placement = Placement::Anywhere {
            bounds: Bounds {
                is_wide: true,
                ..Bounds::NONE
            },
            top_down: true,
        };
        self.map_part(memory, placement, 0, 0)
    }

    pub(crate) fn map_part(
        &self,
        memory: &AddressSpace,
        placement: Placement,
        offset: usize,
        len: usize,
    ) -> Result<Range<usize>, NtStatus> {
        let headers = &self.headers;
        let left = headers
            .mapped_size()
            .checked_sub(offset)
            .filter(|left| *left > 0 && len <= *left)
            .ok_or(NtStatus::INVALID_VIEW_SIZE)?;
        let len = match len {
            0 => left,
            len => len.next_multiple_of(PAGE),
        };
        let mut views = vec![View {
            range: 0..headers.headers_size.next_multiple_of(PAGE as u32) as usize,
            protect: Protect::READ_ONLY,
        }];
        for section in &headers.sections {
            let start = section.address as usize;
            let end = (start + section.mapped_size() as usize).min(headers.mapped_size());
            if start < end {
                views.push(View {
                    range: start..end,
                    protect: Protect::for_section(section.protection),
                });
            }
        }
        let views: Vec<View> = views
            .into_iter()
            .filter_map(|view| {
                let start = view.range.start.max(offset);
                let end = view.range.end.min(offset + len);
                (start < end).then(|| View {
                    range: start - offset..end - offset,
                    protect: view.protect,
                })
            })
            .collect();
        let source = Source {
            file: self.file.as_fd(),
            path: Some(&self.path),
            offset: offset as u64,
            commitment: None,
        };
        let map = |placement| {
            memory.map(
                len,
                placement,
                Kind::Image,
                source,
                Protect::EXECUTE_WRITE_COPY,
                &views,
            )
        };
        let preferred = headers.preferred_base as usize + offset;
        let placement = match placement {
            Placement::Anywhere { bounds, .. } => {
                let mut bounds = bounds;
                if headers.machine == Machine::X86 || is_named(&self.path, SWITCHER) {
                    bounds.highest = bounds.highest.min(HIGHEST_X86_IMAGE);
                }
                if preferred + len - 1 <= memory.highest_within(&bounds, len) {
                    match map(Placement::At(preferred)) {
                        Err(NtStatus::CONFLICTING_ADDRESSES) if headers.is_relocatable() => {}
                        result => {
                            self.trace(&result);
                            return result;
                        }
                    }
                }
                Placement::Anywhere {
                    bounds,
                    top_down: true,
                }
            }
            placement => placement,
        };
        let range = map(placement)?;
        if range.start != preferred {
            self.relocate(memory, &range, offset, &views)?;
        }
        let result = Ok(range);
        self.trace(&result);
        result
    }

    fn trace(&self, mapped: &Result<Range<usize>, NtStatus>) {
        if let Ok(range) = mapped {
            tracing::debug!(path = %self.path.display(), ?range, "mapped image");
        }
    }

    fn relocate(
        &self,
        memory: &AddressSpace,
        range: &Range<usize>,
        offset: usize,
        views: &[View],
    ) -> Result<(), NtStatus> {
        if !self.headers.is_relocatable() {
            return Ok(());
        }
        for view in views {
            let base = range.start + view.range.start;
            memory.protect(base, view.range.len(), Protect::READ_WRITE)?;
        }
        let mut bytes = self.read().map_err(|_| NtStatus::IN_PAGE_ERROR)?;
        let original = bytes.clone();
        relocate(
            &mut bytes,
            &mut self.headers.clone(),
            (range.start - offset) as u64,
        )
        .map_err(|_| NtStatus::INVALID_IMAGE_FORMAT)?;
        for view in views {
            for page in view.range.clone().step_by(PAGE) {
                let part = page + offset..(page + PAGE).min(view.range.end) + offset;
                if bytes[part.clone()] != original[part.clone()] {
                    crate::cpu::copy_out((range.start + page) as u64, &bytes[part])?;
                }
            }
            let base = range.start + view.range.start;
            memory.protect(base, view.range.len(), view.protect)?;
        }
        Ok(())
    }
}
