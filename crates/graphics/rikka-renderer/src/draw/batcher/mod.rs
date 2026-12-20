mod glyphs;
mod output;
mod prepare_retained;
mod sources;

use crate::draw::arena::Span;
use crate::draw::chunks::{Chunk, Segment};
use crate::draw::emit::ResidentRows;
use crate::draw::fades::Fades;
use crate::draw::instance::GpuInstance;
use crate::draw::retained::PreparedBatch;
use crate::scene::{NodeId, Rank, Scene};
use crate::text::atlas::{AtlasKey, GlyphRef};
use crate::text::glyph_holder::GlyphHolder;
use crate::text::routing::GlyphRoute;
use rikka_gpu::error::Result;

use prepare_retained::{Reach, clips, offsets};

pub(crate) use output::{Batch, Ledgered, Upload, Work};
pub(crate) use sources::Sources;

#[derive(Debug, Default)]
pub(crate) struct Batcher {
    keys: Vec<GlyphRoute>,
    glyphs: Vec<Option<GlyphRef>>,
    glyph_holder: GlyphHolder,
    ahead: Vec<AtlasKey>,
    reach: Vec<(NodeId, Reach)>,
    queue: Vec<NodeId>,
    ranked: Vec<(Option<Rank>, NodeId)>,
    stale: Vec<u32>,
    dropped: Vec<AtlasKey>,
    arrivals: Vec<NodeId>,
    lifted: bool,
    reframed: Vec<NodeId>,
    vacated: Vec<Span>,
    rows: ResidentRows,
    scratch: Vec<GpuInstance>,
    fades: Fades,
    local_chunks: Vec<Chunk>,
    local_segments: Vec<Segment>,
    surface: Vec<bool>,
    spliced: Vec<Segment>,
}

impl Batcher {
    pub(crate) fn prepare(&mut self, scene: &mut Scene, sources: &mut Sources<'_>) -> Result<()> {
        let book_revision = sources.book.revision();
        let mut cache = scene.cache.take().unwrap_or_default();
        cache.prepared = None;
        scene.take_changes(&mut cache.changes);
        let mut zooms = std::mem::take(&mut cache.zooms);
        match cache.changes.reset {
            true => zooms.clear(),
            false => zooms.forget(&cache.changes.removed),
        }
        let prepared = self.prepare_retained(scene, &mut cache, &mut zooms, sources);
        cache.zooms = zooms;
        let outcome = match prepared {
            Ok(work) => {
                cache.prepared = Some(PreparedBatch {
                    owner: sources.owner.clone(),
                    work,
                    book_revision,
                });
                Ok(())
            }
            Err(error) => {
                cache.forget(&mut sources.atlas.lock());
                scene.damage_all();
                Err(error)
            }
        };
        scene.cache = Some(cache);
        outcome
    }

    pub(crate) fn batch(scene: &Scene) -> Option<Batch<'_>> {
        let retained = scene.cache.as_ref()?.retained.as_ref()?;
        Some(Batch {
            chunks: &retained.chunks,
            segments: &retained.segments,
            textured: &retained.textured,
            retained,
            upload: Upload {
                scene: scene.id(),
                instances: Ledgered {
                    data: &retained.arena.data,
                    ledger: &retained.arena.ledger,
                },
                groups: offsets(&retained.groups),
                clips: clips(&retained.groups),
                shown: Ledgered {
                    data: &retained.shown.words,
                    ledger: &retained.shown.ledger,
                },
                captured: Ledgered {
                    data: &retained.captured.words,
                    ledger: &retained.captured.ledger,
                },
                moves: Ledgered {
                    data: &retained.moves.offsets,
                    ledger: &retained.moves.ledger,
                },
                extras: Ledgered {
                    data: &retained.extras.clips.entries,
                    ledger: &retained.extras.clips.ledger,
                },
                paints: Ledgered {
                    data: &retained.extras.paints.entries,
                    ledger: &retained.extras.paints.ledger,
                },
            },
        })
    }
}
