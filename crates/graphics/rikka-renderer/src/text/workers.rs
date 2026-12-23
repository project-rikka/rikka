use std::collections::VecDeque;
use std::io;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

use rikka_sync::{Jobs, Mutex, SpawnError, WorkQueue};
use rikka_text::{CurveBlob, GlyphRaster};

use crate::text::atlas::{AtlasKey, RasterizedGlyph, SharedAtlas, draw};
use rikka_gpu::core::frame::FrameTimeline;

const MAX_WORKERS: usize = 3;

const SHARED_FROM: usize = 12;

const AHEAD_BATCH: usize = 8;

const MAX_AHEAD: usize = 512;

pub(crate) struct GlyphWorkers {
    queue: Arc<WorkQueue<GlyphJobs>>,
    atlas: SharedAtlas,
    timeline: Arc<FrameTimeline>,
    threads: Mutex<Vec<JoinHandle<()>>>,
    most: usize,
}

#[derive(Default)]
struct GlyphJobs {
    urgent: VecDeque<Urgent>,
    ahead: VecDeque<AtlasKey>,
}

impl Jobs for GlyphJobs {
    type Job = Job;

    fn waiting(&self) -> usize {
        self.urgent.len() + self.ahead.len().div_ceil(AHEAD_BATCH)
    }

    fn take(&mut self) -> Option<Job> {
        if let Some(urgent) = self.urgent.pop_front() {
            return Some(Job::Urgent(urgent));
        }
        let batch = self.ahead.len().min(AHEAD_BATCH);
        (batch > 0).then(|| Job::Ahead(self.ahead.drain(..batch).collect()))
    }
}

struct Urgent {
    keys: Vec<AtlasKey>,
    reply: Sender<Vec<RasterizedGlyph>>,
}

enum Job {
    Urgent(Urgent),
    Ahead(Vec<AtlasKey>),
}

impl GlyphWorkers {
    pub(crate) fn new(atlas: SharedAtlas, timeline: Arc<FrameTimeline>) -> Self {
        Self {
            queue: Arc::default(),
            atlas,
            timeline,
            threads: Mutex::new(Vec::new()),
            most: std::thread::available_parallelism()
                .map_or(1, |cores| cores.get() / 2)
                .clamp(1, MAX_WORKERS),
        }
    }

    pub(crate) fn draw_ahead(&self, keys: impl IntoIterator<Item = AtlasKey>) {
        let mut dropped = Vec::new();
        self.submit(|jobs| {
            jobs.ahead.extend(keys);
            let excess = jobs.ahead.len().saturating_sub(MAX_AHEAD);
            dropped.extend(jobs.ahead.drain(..excess));
        });
        if !dropped.is_empty() {
            self.atlas.lock().cancel_warming(&dropped);
        }
    }

    pub(crate) fn draw_all(
        &self,
        raster: &mut GlyphRaster,
        keys: Vec<AtlasKey>,
    ) -> Vec<RasterizedGlyph> {
        let mut blob = CurveBlob::new();
        if keys.len() < SHARED_FROM {
            return keys
                .into_iter()
                .map(|key| draw(raster, &mut blob, key))
                .collect();
        }
        let share = keys.len().div_ceil(self.most + 1);
        let mut chunks = keys.chunks(share);
        let own = chunks.next().unwrap_or_default();
        let (reply, replies) = channel();
        let sent: Vec<&[AtlasKey]> = chunks.collect();
        self.submit(|jobs| {
            jobs.urgent.extend(sent.iter().map(|chunk| Urgent {
                keys: chunk.to_vec(),
                reply: reply.clone(),
            }));
        });
        drop(reply);
        let mut drawn: Vec<RasterizedGlyph> = own
            .iter()
            .map(|&key| draw(raster, &mut blob, key))
            .collect();
        let mut answered = 0;
        while let Ok(part) = replies.recv() {
            answered += part.len();
            drawn.extend(part);
        }
        if answered < keys.len() - own.len() {
            let have: rustc_hash::FxHashSet<AtlasKey> =
                drawn.iter().map(RasterizedGlyph::key).collect();
            for &key in sent.iter().flat_map(|chunk| chunk.iter()) {
                if !have.contains(&key) {
                    drawn.push(draw(raster, &mut blob, key));
                }
            }
        }
        drawn
    }

    fn submit(&self, add: impl FnOnce(&mut GlyphJobs)) {
        let submitted = self.queue.submit(self.most, add, || self.spawn_worker());
        if let Err(SpawnError { source, stranded }) = submitted {
            tracing::warn!("failed to spawn glyph worker: {source}");
            self.atlas.lock().cancel_warming(&Vec::from(stranded.ahead));
        }
    }

    fn spawn_worker(&self) -> io::Result<()> {
        let queue = Arc::clone(&self.queue);
        let atlas = Arc::clone(&self.atlas);
        let timeline = Arc::clone(&self.timeline);
        let thread = std::thread::Builder::new()
            .name(String::from("rikka-glyphs"))
            .spawn(move || work(&queue, &atlas, &timeline))?;
        let mut threads = self.threads.lock();
        threads.retain(|thread| !thread.is_finished());
        threads.push(thread);
        Ok(())
    }
}

impl Drop for GlyphWorkers {
    fn drop(&mut self) {
        self.queue.with(std::mem::take);
        self.queue.close();
        for thread in self.threads.get_mut().drain(..) {
            let _ = thread.join();
        }
    }
}

fn work(queue: &WorkQueue<GlyphJobs>, atlas: &SharedAtlas, timeline: &FrameTimeline) {
    let mut raster = GlyphRaster::new();
    let mut blob = CurveBlob::new();
    let mut draw_each = |keys: Vec<AtlasKey>| -> Vec<RasterizedGlyph> {
        keys.into_iter()
            .map(|key| draw(&mut raster, &mut blob, key))
            .collect()
    };
    queue.serve(|job| match job {
        Job::Urgent(urgent) => {
            let _ = urgent.reply.send(draw_each(urgent.keys));
        }
        Job::Ahead(mut keys) => {
            {
                let mut atlas = atlas.lock();
                keys.retain(|key| atlas.is_wanted(key));
            }
            if keys.is_empty() {
                return;
            }
            let drawn = draw_each(keys);
            let completed = timeline.completed();
            let mut atlas = atlas.lock();
            for drawn in drawn {
                atlas.warmed(drawn, completed);
            }
        }
    });
}
