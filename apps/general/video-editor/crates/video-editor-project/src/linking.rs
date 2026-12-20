use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::clip::{Clip, ClipId, Source};
use crate::edit::Applied;
use crate::error::{Error, Result};
use crate::footage::Mix;
use crate::media::{Stream, Streams};
use crate::project::{Edge, Project};
use crate::property::Field;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LinkId(pub(crate) u64);

impl LinkId {
    #[must_use]
    pub fn number(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Follow {
    Always,
    Edge(Edge),
    SameMedia,
    SameSpan,
}

impl Follow {
    fn keeps(self, asked: &Clip, partner: &Clip) -> bool {
        match self {
            Follow::Always => true,
            Follow::Edge(Edge::Head) => asked.start == partner.start,
            Follow::Edge(Edge::Tail) => asked.end() == partner.end(),
            Follow::SameMedia => partner.media().is_some() && partner.media() == asked.media(),
            Follow::SameSpan => asked.span() == partner.span(),
        }
    }
}

pub(crate) struct Relinking(BTreeMap<LinkId, LinkId>);

impl Relinking {
    pub(crate) fn new() -> Relinking {
        Relinking(BTreeMap::new())
    }

    pub(crate) fn fresh(&mut self, project: &mut Project, old: Option<LinkId>) -> Option<LinkId> {
        let old = old?;
        Some(
            *self
                .0
                .entry(old)
                .or_insert_with(|| LinkId(project.next_id())),
        )
    }
}

impl Project {
    #[must_use]
    pub fn linked(&self, clips: &[ClipId]) -> Vec<ClipId> {
        let asked: BTreeSet<ClipId> = clips.iter().copied().collect();
        let links: BTreeSet<LinkId> = self
            .clips()
            .filter(|(_, clip)| asked.contains(&clip.id))
            .filter_map(|(_, clip)| clip.link)
            .collect();
        let mut grouped = clips.to_vec();
        if links.is_empty() {
            return grouped;
        }
        for (_, clip) in self.clips() {
            if clip.link.is_some_and(|link| links.contains(&link)) && !asked.contains(&clip.id) {
                grouped.push(clip.id);
            }
        }
        grouped
    }

    #[must_use]
    pub fn partners(&self, clips: &[ClipId], follow: Follow) -> Vec<ClipId> {
        let mut grouped: Vec<ClipId> = Vec::with_capacity(clips.len());
        let mut seen = BTreeSet::new();
        for id in clips {
            if seen.insert(*id) {
                grouped.push(*id);
            }
        }
        let groups = self.link_groups();
        for id in clips {
            let Some((_, asked)) = self.locate(*id) else {
                continue;
            };
            let Some(group) = asked.link.and_then(|link| groups.get(&link)) else {
                continue;
            };
            for partner in group {
                if follow.keeps(asked, partner) && seen.insert(partner.id) {
                    grouped.push(partner.id);
                }
            }
        }
        grouped
    }

    fn link_groups(&self) -> BTreeMap<LinkId, Vec<&Clip>> {
        let mut groups: BTreeMap<LinkId, Vec<&Clip>> = BTreeMap::new();
        for (_, clip) in self.clips() {
            if let Some(link) = clip.link {
                groups.entry(link).or_default().push(clip);
            }
        }
        groups
    }

    #[must_use]
    pub fn sync_offsets(&self) -> BTreeMap<ClipId, i64> {
        let mut offsets = BTreeMap::new();
        for group in self.link_groups().values() {
            for clip in group {
                let Some(media) = clip.media() else {
                    continue;
                };
                let Some(partner) = group.iter().find(|other| {
                    other.id != clip.id
                        && other.media() == Some(media)
                        && other.streams() != clip.streams()
                }) else {
                    continue;
                };
                let at = clip.start as f64;
                let offset = ((partner.source_position(at) - clip.source_position(at))
                    / clip.speed())
                .round() as i64;
                if offset != 0 {
                    offsets.insert(clip.id, offset);
                }
            }
        }
        offsets
    }

    #[must_use]
    pub fn is_detachable(&self, clip: &Clip) -> bool {
        clip.streams() == Some(Streams::Both)
            && self.carries(clip, Stream::Picture)
            && self.carries(clip, Stream::Sound)
    }

    pub(crate) fn detach(&mut self, clips: &[ClipId]) -> Result<Applied> {
        self.check_unlocked(clips)?;
        let mut selected = Vec::with_capacity(clips.len() * 2);
        for id in clips {
            let (layer, clip) = self.locate(*id).ok_or(Error::UnknownClip)?;
            if !self.is_detachable(clip) {
                return Err(Error::NotDetachable);
            }
            let span = clip.span();
            let mut sound = clip.clone();
            let link = match clip.link {
                Some(link) => link,
                None => LinkId(self.next_id()),
            };
            sound.id = self.next_clip_id();
            sound.link = Some(link);
            sound.restreamed(Streams::Sound);
            let target = self.free_layer(layer + 1, &span);
            let picture = self
                .layer_mut(layer)
                .find_mut(*id)
                .ok_or(Error::UnknownClip)?;
            picture.link = Some(link);
            picture.restreamed(Streams::Picture);
            selected.extend([*id, sound.id]);
            self.layer_mut(target).place(sound);
        }
        Ok(Applied::selecting(selected))
    }

    pub(crate) fn link(&mut self, clips: &[ClipId]) -> Result<Applied> {
        self.check_unlocked(clips)?;
        let unique: BTreeSet<ClipId> = clips.iter().copied().collect();
        if unique.len() < 2 {
            return Err(Error::NothingToLink);
        }
        let link = LinkId(self.next_id());
        for id in &unique {
            self.held_mut(*id)?.link = Some(link);
        }
        Ok(Applied::selecting(unique.into_iter().collect()))
    }

    pub(crate) fn unlink(&mut self, clips: &[ClipId]) -> Result<Applied> {
        self.check_unlocked(clips)?;
        for id in clips {
            self.held_mut(*id)?.link = None;
        }
        Ok(Applied::default())
    }

    pub(crate) fn normalize_links(&mut self) {
        let mut counts: BTreeMap<LinkId, usize> = BTreeMap::new();
        for (_, clip) in self.clips() {
            if let Some(link) = clip.link {
                *counts.entry(link).or_default() += 1;
            }
        }
        let lonely: BTreeSet<LinkId> = counts
            .into_iter()
            .filter(|(_, count)| *count < 2)
            .map(|(link, _)| link)
            .collect();
        if lonely.is_empty() {
            return;
        }
        let alone = |clip: &Clip| clip.link.is_some_and(|link| lonely.contains(&link));
        for index in 0..self.layers.len() {
            if !self.layers[index].clips.iter().any(|clip| alone(clip)) {
                continue;
            }
            for clip in &mut self.layer_mut(index).clips {
                if alone(clip) {
                    Arc::make_mut(clip).link = None;
                }
            }
        }
    }
}

impl Clip {
    fn restreamed(&mut self, kept: Streams) {
        let Source::Footage {
            streams, treatment, ..
        } = &mut self.source
        else {
            return;
        };
        *streams = kept;
        match kept {
            Streams::Sound => {
                self.motion.keep(|field| matches!(field, Field::Mix(_)));
                self.effects.clear();
                self.animation_presets = Default::default();
                self.transitions = Default::default();
            }
            Streams::Picture => {
                treatment.mix = Mix::default();
                self.motion.keep(|field| !matches!(field, Field::Mix(_)));
            }
            Streams::Both => {}
        }
    }
}
