use std::ops::Range;

use crate::clip::{Clip, ClipId, Source};
use crate::edit::Applied;
use crate::error::{Error, Result};
use crate::footage::Treatment;
use crate::media::{Media, Streams};
use crate::project::Project;

#[derive(Clone, Debug, PartialEq)]
pub struct Excerpt {
    pub media: Media,
    pub source: Range<i64>,
    pub streams: Streams,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Placing {
    #[default]
    Overwrite,
    Insert,
}

impl Project {
    pub(crate) fn lay(
        &mut self,
        excerpts: &[Excerpt],
        at: i64,
        layer: usize,
        placing: Placing,
    ) -> Result<Applied> {
        let layer = Project::layer_within_reach(layer)?;
        let Some(first) = excerpts.first() else {
            return Err(Error::Empty);
        };
        if self.layer(layer).is_some_and(|layer| layer.locked) {
            return Err(Error::Locked);
        }
        self.fit(&first.media);
        let rate = self.format.rate;
        for excerpt in excerpts {
            let frames = excerpt.media.frames(rate);
            if excerpt.source.is_empty() || excerpt.source.start < 0 || excerpt.source.end > frames
            {
                return Err(Error::OutOfReach);
            }
            if !excerpt.media.offers(excerpt.streams) {
                return Err(Error::NoStream(excerpt.media.path().to_path_buf()));
            }
        }
        let at = Project::frame_within_reach(at)?;
        let total: i64 = excerpts
            .iter()
            .map(|excerpt| excerpt.source.end - excerpt.source.start)
            .sum();
        if placing == Placing::Insert {
            self.open_gap(at, total)?;
        }
        let span = at..at + total;
        self.carve(layer, &span);
        let mut cursor = at;
        let mut selected = Vec::with_capacity(excerpts.len());
        for excerpt in excerpts {
            let length = excerpt.source.end - excerpt.source.start;
            let source = Source::Footage {
                media: self.adopt(&excerpt.media),
                source_in: excerpt.source.start,
                streams: excerpt.streams,
                treatment: Treatment::default(),
            };
            let clip = Clip::new(self.next_clip_id(), cursor, length, source);
            selected.push(clip.id);
            self.layer_mut(layer).place(clip);
            cursor += length;
        }
        Ok(Applied::selecting(selected))
    }

    fn open_gap(&mut self, at: i64, by: i64) -> Result<()> {
        let crossing: Vec<ClipId> = self
            .layers
            .iter()
            .filter(|layer| !layer.locked)
            .filter_map(|layer| layer.clip_at(at))
            .filter(|clip| clip.start < at)
            .map(|clip| clip.id)
            .collect();
        self.split_at(&crossing, at)?;
        self.ripple_from(at, by, &[]);
        Ok(())
    }
}
