use std::collections::hash_map::Entry as MapEntry;
#[cfg(unix)]
use std::os::fd::AsFd;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(unix)]
use rikka_gpu::DmabufPlane;
use rikka_gpu::{ComputedFrame, Pixels, TextureFormat};
use rikka_image::{Budget, ColorScheme, Image, ImageLoader, LoadHandle, LoadRequest, Reservation};
use rikka_picture::consume::{
    ComputedConsumer, Content, DamageLog, FeedConsumer, ImportedConsumer, announce_arrival,
};
use rikka_picture::{Changes, ComputedImage, Feed, ImportedBuffer, ImportedFrame, Lease, Pulse};
#[cfg(unix)]
use rikka_renderer::DmabufSpec;
use rikka_renderer::{TextureId, Uploads};
use rikka_types::Rect;
use rikka_ui::{ImageDocument, ImageSource, SourceKey, TextureResolver};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::resources::warn_video_unresolved;
use crate::retired::RetiredTextures;

const DEFAULT_OFF_SCREEN: usize = 64 * 1024 * 1024;

const DEFAULT_DECODE_BUDGET: usize = 128 * 1024 * 1024;

const UPLOAD_PER_FRAME: usize = 16 * 1024 * 1024;

const RING_KEPT: usize = 4;

const FAILED_TTL: Duration = Duration::from_secs(10);

const FAILED_SWEEP: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub struct ImageCache {
    loader: ImageLoader,
    entries: FxHashMap<SourceKey, Entry>,
    live: FxHashSet<SourceKey>,
    visible: FxHashSet<SourceKey>,
    seen: FxHashSet<SourceKey>,
    watched: FxHashSet<SourceKey>,
    hidden_bytes: usize,
    in_flight: Vec<SourceKey>,
    backlog: bool,
    retired: RetiredTextures,
    touched: bool,
    off_screen: usize,
    failures: usize,
    swept: Instant,
    uploads: Option<Uploads>,
    repainted: bool,
    pulsed: Vec<(SourceKey, Pulse)>,
    scheme: ColorScheme,
}

#[derive(Debug)]
struct Entry {
    state: State,
    bytes: usize,
    last_used: u64,
    shown: bool,
    counted: usize,
    asked: ColorScheme,
    follows_scheme: bool,
    stale: Option<Uploaded>,
}

impl Entry {
    fn is_evictable(&self) -> bool {
        !self.shown && self.bytes > 0 && matches!(self.state, State::Ready(_))
    }

    fn is_live(&self) -> bool {
        matches!(
            self.state,
            State::Fed { .. } | State::Received { .. } | State::Handed { .. }
        )
    }

    fn is_forsaken(&self, key: &SourceKey) -> bool {
        !self.shown
            && match &self.state {
                State::Fed { feed, .. } => feed.is_abandoned(),
                State::Received { computed, .. } => computed.is_abandoned(),
                State::Handed { imported, .. } => !imported.needs_hidden_frame(),
                _ => key.is_unreachable(),
            }
    }
}

#[derive(Debug)]
enum State {
    Loading(LoadHandle),
    Pending {
        image: Image,
        reservation: Reservation,
    },
    Ready(Uploaded),
    Fed {
        feed: Feed,
        texture: Option<FedTexture>,
    },
    Received {
        computed: ComputedImage,
        texture: Option<Uploaded>,
    },
    Handed {
        imported: ImportedBuffer,
        textures: Vec<ImportedTexture>,
        current: Option<TextureId>,
        size: Option<(u32, u32)>,
        log: DamageLog,
    },
    Failed {
        at: Instant,
    },
}

#[derive(Debug)]
struct ImportedTexture {
    buffer: u64,
    texture: TextureId,
    lease: Option<Lease>,
}

#[derive(Debug)]
struct FedTexture {
    uploaded: Uploaded,
    video: bool,
}

#[derive(Debug)]
struct Uploaded {
    id: TextureId,
    width: u32,
    height: u32,
}

impl Uploaded {
    fn upload(uploads: &Uploads, image: Image) -> rikka_renderer::Result<Uploaded> {
        let (width, height) = image.dimensions();
        let pixels = image.into_rgba8();
        Uploaded::raw(uploads, width, height, pixels)
    }

    fn raw(
        uploads: &Uploads,
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    ) -> rikka_renderer::Result<Uploaded> {
        let id = uploads.create(Pixels::rgba8(width, height, pixels))?;
        Ok(Uploaded { id, width, height })
    }

    fn id(&self) -> TextureId {
        self.id
    }

    fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn retire(self, retired: &mut RetiredTextures) {
        retired.retire(self.id, None);
    }
}

impl ImportedTexture {
    fn retire(self, retired: &mut RetiredTextures) {
        retired.retire(self.texture, self.lease);
    }
}

#[cfg(unix)]
fn import(uploads: &Uploads, arrival: &ImportedFrame) -> rikka_renderer::Result<TextureId> {
    let planes: Vec<DmabufPlane<'_>> = arrival
        .planes
        .iter()
        .map(|plane| DmabufPlane {
            offset: plane.offset,
            stride: plane.stride,
            fd: plane.fd.as_fd(),
        })
        .collect();
    uploads.import_dmabuf(&DmabufSpec {
        width: arrival.width,
        height: arrival.height,
        fourcc: arrival.fourcc,
        modifier: arrival.modifier,
        planes: &planes,
    })
}

#[cfg(windows)]
fn import(_uploads: &Uploads, arrival: &ImportedFrame) -> rikka_renderer::Result<TextureId> {
    match arrival.planes.first() {
        Some(plane) => match *plane {},
        None => Err(rikka_renderer::Error::Invalid(
            "imported frame has no planes".into(),
        )),
    }
}

impl ImageCache {
    #[must_use]
    pub fn new() -> ImageCache {
        ImageCache::keeping(DEFAULT_OFF_SCREEN)
    }

    #[must_use]
    pub fn keeping(off_screen: usize) -> ImageCache {
        ImageCache {
            loader: ImageLoader::new()
                .with_budget(Budget::new(DEFAULT_DECODE_BUDGET))
                .notifying(announce_arrival),
            entries: FxHashMap::default(),
            live: FxHashSet::default(),
            visible: FxHashSet::default(),
            seen: FxHashSet::default(),
            watched: FxHashSet::default(),
            hidden_bytes: 0,
            in_flight: Vec::new(),
            backlog: false,
            retired: RetiredTextures::default(),
            touched: false,
            off_screen,
            failures: 0,
            swept: Instant::now(),
            uploads: None,
            repainted: false,
            pulsed: Vec::new(),
            scheme: ColorScheme::default(),
        }
    }

    pub(crate) fn set_color_scheme(&mut self, scheme: ColorScheme) {
        self.scheme = scheme;
    }

    pub fn shown<'a>(&mut self, drawn: impl Iterator<Item = &'a SourceKey>) {
        self.touched = false;
        let tick = self.retired.commits();
        let now = Instant::now();
        let mut seen = std::mem::take(&mut self.seen);
        seen.clear();
        for key in drawn {
            if seen.contains(key) {
                continue;
            }
            let Some(entry) = self.entries.get_mut(key) else {
                continue;
            };
            seen.insert(key.clone());
            entry.last_used = tick;
            match entry.shown {
                true => {
                    if let State::Failed { at } = &mut entry.state {
                        *at = now;
                    }
                }
                false => {
                    entry.shown = true;
                    self.refile(key);
                }
            }
        }
        let previous = std::mem::replace(&mut self.visible, seen);
        for key in &previous {
            if self.visible.contains(key) {
                continue;
            }
            let Some(entry) = self.entries.get_mut(key) else {
                continue;
            };
            entry.last_used = tick;
            if let State::Failed { at } = &mut entry.state {
                *at = now;
            }
            entry.shown = false;
            self.refile(key);
        }
        self.seen = previous;
    }

    fn refile(&mut self, key: &SourceKey) {
        let Some(entry) = self.entries.get_mut(key) else {
            return;
        };
        let counted = match entry.is_evictable() {
            true => entry.bytes,
            false => 0,
        };
        self.hidden_bytes = self.hidden_bytes - entry.counted + counted;
        entry.counted = counted;
        let live = entry.is_live();
        let watched = !entry.shown && (live || key.holds_buffer());
        file(&mut self.live, key, live);
        file(&mut self.watched, key, watched);
    }

    fn take(&mut self, key: &SourceKey) -> Option<Entry> {
        let entry = self.entries.remove(key)?;
        self.hidden_bytes -= entry.counted;
        self.live.remove(key);
        self.visible.remove(key);
        self.watched.remove(key);
        Some(entry)
    }

    fn discard(&mut self, key: &SourceKey) {
        if let Some(entry) = self.take(key) {
            self.forget(entry);
        }
    }

    pub(crate) fn is_touched(&self) -> bool {
        self.touched
    }

    pub fn commit(
        &mut self,
        uploads: &impl AsRef<Uploads>,
        settled: &mut Vec<SourceKey>,
        updated: &mut Vec<TextureId>,
    ) {
        self.commit_beside(None, uploads.as_ref(), settled, updated);
    }

    pub(crate) fn commits(&self) -> u64 {
        self.retired.commits()
    }

    pub(crate) fn retire(&mut self, texture: TextureId) {
        self.retired.retire(texture, None);
    }

    pub(crate) fn commit_beside(
        &mut self,
        painted_from: Option<u64>,
        uploads: &Uploads,
        settled: &mut Vec<SourceKey>,
        updated: &mut Vec<TextureId>,
    ) {
        self.uploads = Some(uploads.clone());
        self.feed(uploads, settled, updated);
        self.receive(uploads, settled, updated);
        self.hand_over(uploads, settled, updated);
        self.advance(uploads, settled);
        self.evict();
        self.sweep();
        self.retired.committed();
        self.retired.destroy_before(painted_from, uploads);
    }

    fn advance(&mut self, uploads: &Uploads, settled: &mut Vec<SourceKey>) {
        let mut room = UPLOAD_PER_FRAME;
        self.backlog = false;
        let mut flying = Vec::with_capacity(self.in_flight.len());
        let mut given_up = Vec::new();

        for key in std::mem::take(&mut self.in_flight) {
            let Some(entry) = self.entries.get_mut(&key) else {
                continue;
            };
            if !entry.shown {
                given_up.push(key);
                continue;
            }
            if let State::Loading(handle) = &entry.state {
                if !handle.is_ready() {
                    flying.push(key);
                    continue;
                }
                match handle.try_take() {
                    None => {
                        flying.push(key);
                        continue;
                    }
                    Some(Ok(image)) => {
                        entry.follows_scheme = handle.follows_color_scheme();
                        let reservation = self.loader.budget().reserve_now(pixel_bytes(&image));
                        entry.state = State::Pending { image, reservation };
                    }
                    Some(Err(error)) => {
                        tracing::warn!(source = ?key, "failed to decode image: {error}");
                        entry.state = State::Failed { at: Instant::now() };
                        if let Some(stale) = entry.stale.take() {
                            stale.retire(&mut self.retired);
                        }
                        self.failures += 1;
                        settled.push(key);
                        continue;
                    }
                }
            }
            if !matches!(entry.state, State::Pending { .. }) {
                continue;
            }
            if room == 0 {
                self.backlog = true;
                flying.push(key);
                continue;
            }
            let State::Pending { image, reservation } =
                std::mem::replace(&mut entry.state, State::Failed { at: Instant::now() })
            else {
                continue;
            };
            let bytes = pixel_bytes(&image);
            let uploaded = Uploaded::upload(uploads, image);
            drop(reservation);
            match uploaded {
                Ok(texture) => {
                    entry.state = State::Ready(texture);
                    entry.bytes = bytes;
                    room = room.saturating_sub(bytes);
                }
                Err(error) => {
                    tracing::warn!("failed to upload image: {error}");
                    self.failures += 1;
                }
            }
            if let Some(stale) = entry.stale.take() {
                stale.retire(&mut self.retired);
            }
            settled.push(key);
        }

        self.in_flight = flying;
        for key in given_up {
            self.discard(&key);
        }
    }

    fn feed(
        &mut self,
        uploads: &Uploads,
        settled: &mut Vec<SourceKey>,
        updated: &mut Vec<TextureId>,
    ) {
        for key in &self.live {
            let Some(entry) = self.entries.get_mut(key) else {
                continue;
            };
            let State::Fed { feed, texture } = &mut entry.state else {
                continue;
            };
            if !feed.is_attached() {
                feed.attach(uploads.video_device());
            }
            let Some(arrival) = feed.take() else { continue };
            if let Some(pulse) = feed.pulse() {
                self.pulsed.push((key.clone(), pulse));
            }
            let size = (arrival.width, arrival.height);
            let video = matches!(arrival.content, Content::Video(_));
            let fitting = texture
                .as_ref()
                .filter(|kept| kept.uploaded.dimensions() == size && kept.video == video);
            if let Some(kept) = fitting {
                let id = kept.uploaded.id();
                let shown = match arrival.content {
                    Content::Video(frame) => unsafe { uploads.submit_video_frame(id, frame) },
                    Content::Pixels(pixels) => uploads.update(id, TextureFormat::Rgba8, pixels),
                };
                match shown {
                    Ok(()) => updated.push(id),
                    Err(error) => tracing::warn!("failed to upload feed frame: {error}"),
                }
                continue;
            }
            if let Some(stale) = texture.take() {
                stale.uploaded.retire(&mut self.retired);
            }
            let made = match arrival.content {
                Content::Video(frame) => uploads
                    .blank(size.0, size.1)
                    .and_then(|id| unsafe { uploads.submit_video_frame(id, frame) }.map(|()| id)),
                Content::Pixels(pixels) => uploads.create(Pixels::rgba8(size.0, size.1, pixels)),
            };
            match made {
                Ok(id) => {
                    entry.bytes = size.0 as usize * size.1 as usize * 4;
                    *texture = Some(FedTexture {
                        uploaded: Uploaded {
                            id,
                            width: size.0,
                            height: size.1,
                        },
                        video,
                    });
                    settled.push(key.clone());
                }
                Err(error) => {
                    tracing::warn!("failed to upload initial feed frame: {error}");
                    entry.bytes = 0;
                }
            }
        }
    }

    fn receive(
        &mut self,
        uploads: &Uploads,
        settled: &mut Vec<SourceKey>,
        updated: &mut Vec<TextureId>,
    ) {
        for key in &self.live {
            let Some(entry) = self.entries.get_mut(key) else {
                continue;
            };
            let State::Received { computed, texture } = &mut entry.state else {
                continue;
            };
            let took = take_frame(
                uploads,
                computed,
                texture,
                &mut entry.bytes,
                &mut self.retired,
            );
            if took.made {
                settled.push(key.clone());
            }
            updated.extend(took.refreshed);
        }
    }

    fn hand_over(
        &mut self,
        uploads: &Uploads,
        settled: &mut Vec<SourceKey>,
        updated: &mut Vec<TextureId>,
    ) {
        let reclaimer = uploads.reclaimer();
        let mut refused = Vec::new();
        let mut repainted = false;
        for key in &self.live {
            let Some(entry) = self.entries.get_mut(key) else {
                continue;
            };
            let State::Handed {
                imported,
                textures,
                current,
                size,
                log,
            } = &mut entry.state
            else {
                continue;
            };
            if !entry.shown {
                for spare in textures.extract_if(.., |held| Some(held.texture) != *current) {
                    spare.retire(&mut self.retired);
                }
                continue;
            }
            let Some(mut arrival) = imported.take() else {
                continue;
            };
            if let Some(pulse) = arrival.pulse.take() {
                self.pulsed.push((key.clone(), pulse));
            }
            let lease = arrival.lease.take();
            let shaped = (arrival.width, arrival.height);
            let damage = arrival
                .damage
                .take()
                .filter(|_| current.is_some() && *size == Some(shaped))
                .map(|areas| fractions(&areas, shaped));
            *size = Some(shaped);
            let partial = log.record(damage);
            repainted |= partial;

            if let Some(superseded) = textures.iter_mut().find(|imported| {
                Some(imported.texture) == *current && imported.buffer != arrival.buffer
            }) && let Some(lease) = superseded.lease.take()
            {
                reclaimer.defer_drop(lease);
            }

            if let Some(imported) = textures
                .iter_mut()
                .find(|imported| imported.buffer == arrival.buffer)
            {
                uploads.notify_committed(imported.texture);
                if !partial {
                    updated.push(imported.texture);
                }
                *current = Some(imported.texture);
                if let Some(stale) = std::mem::replace(&mut imported.lease, lease) {
                    reclaimer.defer_drop(stale);
                }
                continue;
            }

            let made = import(uploads, &arrival);
            match made {
                Ok(texture) => {
                    textures.push(ImportedTexture {
                        buffer: arrival.buffer,
                        texture,
                        lease,
                    });
                    *current = Some(texture);
                    settled.push(key.clone());
                    if !partial {
                        updated.push(texture);
                    }
                }
                Err(error) => {
                    tracing::warn!("failed to import buffer: {error}");
                    refused.push(key.clone());
                    continue;
                }
            }
            while textures.len() > RING_KEPT {
                textures.remove(0).retire(&mut self.retired);
            }
        }
        self.repainted |= repainted;

        for key in refused {
            let Some(entry) = self.entries.get_mut(&key) else {
                continue;
            };
            if let State::Handed { textures, .. } = &mut entry.state {
                for imported in std::mem::take(textures) {
                    imported.retire(&mut self.retired);
                }
            }
            entry.state = State::Failed { at: Instant::now() };
            self.failures += 1;
            self.refile(&key);
            settled.push(key);
        }
    }

    pub(crate) fn has_backlog(&self) -> bool {
        self.backlog
    }

    #[must_use]
    pub fn is_loading(&self) -> bool {
        !self.in_flight.is_empty()
    }

    #[must_use]
    pub fn has_work(&self) -> bool {
        !self.in_flight.is_empty()
            || !self.live.is_empty()
            || !self.retired.is_empty()
            || self.owes_eviction()
            || self.sweep_due()
    }

    pub fn release(&mut self, uploads: &impl AsRef<Uploads>) {
        let uploads = uploads.as_ref();
        self.uploads = None;
        self.in_flight.clear();
        self.live.clear();
        self.visible.clear();
        self.watched.clear();
        self.hidden_bytes = 0;
        for (_, entry) in std::mem::take(&mut self.entries) {
            self.forget(entry);
        }
        self.retired.destroy_before(None, uploads);
    }

    pub fn take_repainted(&mut self) -> bool {
        std::mem::take(&mut self.repainted)
    }

    pub(crate) fn take_pulsed(&mut self) -> Vec<(SourceKey, Pulse)> {
        std::mem::take(&mut self.pulsed)
    }

    fn changes(&self, source: &ImageSource, since: u64) -> Changes {
        match self.entries.get(&source.key()).map(|entry| &entry.state) {
            Some(State::Handed { log, .. }) => log.since(since),
            _ => Changes::UNKNOWN,
        }
    }

    pub fn resolver(&mut self) -> CacheResolver<'_> {
        CacheResolver { cache: self }
    }

    fn resolve(&mut self, source: &ImageSource) -> Option<TextureId> {
        if let ImageSource::Texture { id, .. } = source {
            return Some(*id);
        }
        if let ImageSource::Video(_) = source {
            warn_video_unresolved();
            return None;
        }
        let key = source.key();
        let ImageCache {
            loader,
            entries,
            in_flight,
            retired,
            touched,
            failures,
            uploads,
            scheme,
            ..
        } = self;
        let entry = match entries.entry(key.clone()) {
            MapEntry::Occupied(occupied) => occupied.into_mut(),
            MapEntry::Vacant(vacant) => {
                let mut state = start(loader, source, *scheme);
                let mut bytes = 0;
                if let (State::Received { computed, texture }, Some(uploads)) =
                    (&mut state, uploads.as_ref())
                {
                    take_frame(uploads, computed, texture, &mut bytes, retired);
                }
                match state {
                    State::Loading(_) | State::Pending { .. } => {
                        in_flight.push(vacant.key().clone());
                    }
                    State::Failed { .. } => *failures += 1,
                    State::Ready(_)
                    | State::Fed { .. }
                    | State::Received { .. }
                    | State::Handed { .. } => {}
                }
                vacant.insert(Entry {
                    state,
                    bytes,
                    last_used: retired.commits(),
                    shown: false,
                    counted: 0,
                    asked: *scheme,
                    follows_scheme: false,
                    stale: None,
                })
            }
        };
        entry.last_used = retired.commits();
        let revealed = !entry.shown;
        *touched |= revealed;
        entry.shown = true;
        if entry.follows_scheme && entry.asked != *scheme && matches!(entry.state, State::Ready(_))
        {
            if let State::Ready(texture) =
                std::mem::replace(&mut entry.state, start(loader, source, *scheme))
            {
                entry.stale = Some(texture);
            }
            entry.asked = *scheme;
            in_flight.push(key.clone());
        }
        let resolved = match &mut entry.state {
            State::Ready(texture) => Some(texture.id()),
            State::Fed { texture, .. } => texture.as_ref().map(|kept| kept.uploaded.id()),
            State::Received { texture, .. } => texture.as_ref().map(Uploaded::id),
            State::Handed { current, .. } => *current,
            State::Failed { at } => {
                *at = Instant::now();
                None
            }
            State::Loading(_) | State::Pending { .. } => entry.stale.as_ref().map(Uploaded::id),
        };
        if revealed {
            self.visible.insert(key.clone());
            self.refile(&key);
        }
        resolved
    }

    fn evict(&mut self) {
        let forsaken: Vec<SourceKey> = self
            .watched
            .iter()
            .filter(|key| self.is_forsaken(key))
            .cloned()
            .collect();
        for key in forsaken {
            self.discard(&key);
        }

        if self.hidden_bytes <= self.off_screen {
            return;
        }
        let mut candidates: Vec<(u64, SourceKey)> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.is_evictable())
            .map(|(key, entry)| (entry.last_used, key.clone()))
            .collect();
        candidates.sort_unstable_by_key(|(last_used, _)| *last_used);
        for (_, key) in candidates {
            if self.hidden_bytes <= self.off_screen {
                break;
            }
            self.discard(&key);
        }
    }

    fn is_forsaken(&self, key: &SourceKey) -> bool {
        self.entries
            .get(key)
            .is_some_and(|entry| entry.is_forsaken(key))
    }

    fn owes_eviction(&self) -> bool {
        self.hidden_bytes > self.off_screen || self.watched.iter().any(|key| self.is_forsaken(key))
    }

    fn forget(&mut self, entry: Entry) {
        let retired = &mut self.retired;
        if let Some(stale) = entry.stale {
            stale.retire(retired);
        }
        match entry.state {
            State::Ready(texture) => texture.retire(retired),
            State::Fed { texture, .. } => {
                if let Some(kept) = texture {
                    kept.uploaded.retire(retired);
                }
            }
            State::Received { texture, .. } => {
                if let Some(texture) = texture {
                    texture.retire(retired);
                }
            }
            State::Handed { textures, .. } => {
                for imported in textures {
                    imported.retire(retired);
                }
            }
            State::Failed { .. } => self.failures -= 1,
            State::Loading(_) | State::Pending { .. } => {}
        }
    }

    fn sweep(&mut self) {
        if !self.sweep_due() {
            return;
        }
        self.swept = Instant::now();
        let expired: Vec<SourceKey> = self
            .entries
            .iter()
            .filter(|(_, entry)| {
                matches!(entry.state, State::Failed { at } if !entry.shown && at.elapsed() >= FAILED_TTL)
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in expired {
            self.discard(&key);
        }
    }

    fn sweep_due(&self) -> bool {
        self.failures > 0 && self.swept.elapsed() >= FAILED_SWEEP
    }
}

impl Default for ImageCache {
    fn default() -> ImageCache {
        ImageCache::new()
    }
}

#[derive(Debug)]
pub struct CacheResolver<'a> {
    cache: &'a mut ImageCache,
}

impl TextureResolver for CacheResolver<'_> {
    fn resolve(&mut self, source: &ImageSource) -> Option<TextureId> {
        self.cache.resolve(source)
    }

    fn changes(&mut self, source: &ImageSource, since: u64) -> Changes {
        self.cache.changes(source, since)
    }
}

#[derive(Default)]
struct ComputedOutcome {
    made: bool,
    refreshed: Option<TextureId>,
}

fn take_frame(
    uploads: &Uploads,
    computed: &ComputedImage,
    texture: &mut Option<Uploaded>,
    bytes: &mut usize,
    retired: &mut RetiredTextures,
) -> ComputedOutcome {
    let mut took = ComputedOutcome::default();
    let has_texture = texture.is_some();
    let upload =
        |frame: ComputedFrame| took = upload_frame(uploads, &frame, texture, bytes, retired);
    match has_texture {
        true => computed.upload_when_ready(upload),
        false => computed.upload_now(upload),
    }
    took
}

fn upload_frame(
    uploads: &Uploads,
    frame: &ComputedFrame,
    texture: &mut Option<Uploaded>,
    bytes: &mut usize,
    retired: &mut RetiredTextures,
) -> ComputedOutcome {
    let mut took = ComputedOutcome::default();
    let (width, height) = (frame.width(), frame.height());
    let shaped = texture
        .as_ref()
        .is_some_and(|uploaded| uploaded.dimensions() == (width, height));
    if !shaped {
        if let Some(stale) = texture.take() {
            stale.retire(retired);
        }
        match uploads.create_compute_target(width, height) {
            Ok(id) => {
                *bytes = width as usize * height as usize * 4;
                took.made = true;
                *texture = Some(Uploaded { id, width, height });
            }
            Err(error) => {
                tracing::warn!("failed to allocate texture for computed image: {error}");
                *bytes = 0;
                return took;
            }
        }
    }
    let Some(target) = texture.as_ref() else {
        return took;
    };
    for (at, copy) in frame.parts() {
        if let Err(error) = uploads.copy_computed(target.id(), *at, copy.clone()) {
            tracing::warn!("failed to present computed image: {error}");
        }
    }
    if shaped {
        took.refreshed = Some(target.id());
    }
    took
}

fn file(set: &mut FxHashSet<SourceKey>, key: &SourceKey, member: bool) {
    match member {
        true => {
            if !set.contains(key) {
                set.insert(key.clone());
            }
        }
        false => {
            set.remove(key);
        }
    }
}

fn pixel_bytes(image: &Image) -> usize {
    usize::try_from(image.pixel_count()).unwrap_or(usize::MAX) * 4
}

fn request<'a>(loader: &'a ImageLoader, document: &ImageDocument) -> LoadRequest<'a> {
    match document {
        ImageDocument::Path(path) => loader.read(path.to_path_buf()),
        ImageDocument::Bytes(bytes) => loader.read(Arc::clone(bytes)),
    }
}

fn start(loader: &ImageLoader, source: &ImageSource, scheme: ColorScheme) -> State {
    match source {
        ImageSource::Path(path) => State::Loading(loader.load(path.to_path_buf())),
        ImageSource::Stamped(file) => State::Loading(loader.load(file.path().to_path_buf())),
        ImageSource::Bytes(bytes) => State::Loading(loader.load(Arc::clone(bytes))),
        ImageSource::Rgba {
            width,
            height,
            pixels,
        } => match Image::from_rgba8(*width, *height, pixels.to_vec()) {
            Ok(image) => {
                let reservation = loader.budget().reserve_now(pixel_bytes(&image));
                State::Pending { image, reservation }
            }
            Err(error) => {
                tracing::warn!("failed to upload {width}x{height} RGBA image: {error}");
                State::Failed { at: Instant::now() }
            }
        },
        ImageSource::Reduced(reduced) => State::Loading(
            request(loader, reduced.document())
                .thumbnail(reduced.longest(), reduced.longest())
                .submit(),
        ),
        ImageSource::Vector(vector) => match vector.size() {
            Some((width, height)) => State::Loading(
                request(loader, vector.document())
                    .vector(width, height)
                    .color_scheme(scheme)
                    .submit(),
            ),
            None => {
                tracing::warn!("vector image resolved before its size is known");
                State::Failed { at: Instant::now() }
            }
        },
        ImageSource::Computed(computed) => State::Received {
            computed: computed.clone(),
            texture: None,
        },
        ImageSource::Feed(feed) => State::Fed {
            feed: feed.clone(),
            texture: None,
        },
        ImageSource::Imported(imported) => State::Handed {
            imported: imported.clone(),
            textures: Vec::new(),
            current: None,
            size: None,
            log: DamageLog::default(),
        },
        ImageSource::Texture { .. } | ImageSource::Video(_) => State::Failed { at: Instant::now() },
    }
}

fn fractions(areas: &[Rect], (width, height): (u32, u32)) -> Vec<Rect> {
    let (width, height) = (width as f32, height as f32);
    areas
        .iter()
        .map(|area| {
            Rect::new(
                (area.x() - 1.0) / width,
                (area.y() - 1.0) / height,
                (area.width() + 2.0) / width,
                (area.height() + 2.0) / height,
            )
        })
        .collect()
}
