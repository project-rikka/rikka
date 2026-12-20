use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::Arc;

use crate::animation_presets::mixed;
use crate::clip::{Clip, ClipId};
use crate::project::{Edge, Project};

use super::edit_point::EditPoint;
use super::transition::Transition;

#[derive(Clone, Debug, PartialEq)]
pub struct TransitionSpan<'a> {
    pub edit_point: EditPoint,
    pub layer: usize,
    pub transition: &'a Transition,
    pub out: Option<&'a Arc<Clip>>,
    pub into: Option<&'a Arc<Clip>>,
    pub cut: i64,
    pub span: Range<i64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrozenFrames {
    pub out: i64,
    pub into: i64,
}

impl TransitionSpan<'_> {
    #[must_use]
    pub fn covers(&self, frame: i64) -> bool {
        self.span.contains(&frame)
    }

    #[must_use]
    pub fn length(&self) -> i64 {
        self.span.end - self.span.start
    }

    #[must_use]
    pub fn progress(&self, at: f64) -> f64 {
        let length = self.length().max(1) as f64;
        ((at - self.span.start as f64) / length).clamp(0.0, 1.0)
    }
    #[must_use]
    pub fn seed(&self) -> u32 {
        let id = |clip: Option<&Arc<Clip>>| clip.map_or(0, |clip| clip.id().0);
        (mixed(id(self.out) << 32 ^ id(self.into)) >> 32) as u32
    }
}

#[derive(Clone, Copy, Debug)]
struct Parts {
    head: i64,
    tail: i64,
}

struct Run<'a> {
    project: &'a Project,
    layer: usize,
    clips: &'a [Arc<Clip>],
}

impl<'a> Run<'a> {
    fn new(project: &'a Project, layer: usize) -> Option<Run<'a>> {
        let clips = project.layer(layer)?.clips();
        Some(Run {
            project,
            layer,
            clips,
        })
    }

    fn joined(&self, at: usize) -> bool {
        self.clips
            .get(at + 1)
            .is_some_and(|next| self.project.joins(&self.clips[at], next))
    }

    fn follows(&self, at: usize) -> bool {
        at > 0 && self.joined(at - 1)
    }

    fn parts(&self, at: usize) -> Parts {
        let clip = &self.clips[at];
        let head = clip
            .transitions
            .into
            .map_or(0, |into| match self.follows(at) {
                true => into.after,
                false => into.length(),
            });
        let tail = match self.joined(at) {
            true => self.clips[at + 1]
                .transitions
                .into
                .map_or(0, |into| into.before),
            false => clip.transitions.out.map_or(0, |out| out.length()),
        };
        let total = head + tail;
        match total > clip.length() {
            true => {
                let head = head * clip.length() / total;
                Parts {
                    head,
                    tail: clip.length() - head,
                }
            }
            false => Parts { head, tail },
        }
    }

    fn spans(&self, at: usize) -> impl Iterator<Item = TransitionSpan<'a>> + use<'a> {
        let clips = self.clips;
        let clip = &clips[at];
        let parts = self.parts(at);
        let into = clip.transitions.into.as_ref().map(|into| {
            let (out, from) = match self.follows(at) {
                true => (Some(&clips[at - 1]), clip.start() - self.parts(at - 1).tail),
                false => (None, clip.start()),
            };
            TransitionSpan {
                edit_point: EditPoint::head(clip.id()),
                layer: self.layer,
                transition: into,
                out,
                into: Some(clip),
                cut: clip.start(),
                span: from..clip.start() + parts.head,
            }
        });
        let out = clip
            .transitions
            .out
            .as_ref()
            .filter(|_| !self.joined(at))
            .map(|out| TransitionSpan {
                edit_point: EditPoint::tail(clip.id()),
                layer: self.layer,
                transition: out,
                out: Some(clip),
                into: None,
                cut: clip.end(),
                span: clip.end() - parts.tail..clip.end(),
            });
        [into, out]
            .into_iter()
            .flatten()
            .filter(|transition_span| transition_span.length() > 0)
    }

    fn spans_from(&self, first: usize) -> impl Iterator<Item = TransitionSpan<'a>> {
        (first..self.clips.len()).flat_map(|at| self.spans(at))
    }
}

impl Project {
    #[must_use]
    pub fn transition_spans(&self, layer: usize) -> Vec<TransitionSpan<'_>> {
        Run::new(self, layer).map_or_else(Vec::new, |run| run.spans_from(0).collect())
    }

    #[must_use]
    pub fn transition_span(&self, edit_point: EditPoint) -> Option<TransitionSpan<'_>> {
        let edit_point = self.canonical_edit_point(edit_point)?;
        let (layer, _) = self.locate(edit_point.clip)?;
        let run = Run::new(self, layer)?;
        let at = run
            .clips
            .iter()
            .position(|clip| clip.id() == edit_point.clip)?;
        run.spans(at)
            .find(|transition_span| transition_span.edit_point == edit_point)
    }

    #[must_use]
    pub fn transition_span_at(&self, layer: usize, frame: i64) -> Option<TransitionSpan<'_>> {
        let run = Run::new(self, layer)?;
        let after = run.clips.partition_point(|clip| clip.start() <= frame);
        let first = after.saturating_sub(1);
        (first..run.clips.len().min(after + 1))
            .flat_map(|at| run.spans(at))
            .find(|transition_span| transition_span.covers(frame))
    }

    pub(crate) fn next_transition_bound(&self, layer: usize, after: i64) -> Option<i64> {
        let run = Run::new(self, layer)?;
        let first = run.clips.partition_point(|clip| clip.end() <= after);
        run.spans_from(first)
            .flat_map(|transition_span| [transition_span.span.start, transition_span.span.end])
            .find(|frame| *frame > after)
    }

    #[must_use]
    pub fn transition(&self, edit_point: EditPoint) -> Option<&Transition> {
        let edit_point = self.canonical_edit_point(edit_point)?;
        let (_, clip) = self.locate(edit_point.clip)?;
        clip.transitions.at(edit_point.edge)
    }

    #[must_use]
    pub fn joins(&self, before: &Clip, after: &Clip) -> bool {
        before.end() == after.start() && self.is_visual(before) && self.is_visual(after)
    }

    #[must_use]
    pub fn canonical_edit_point(&self, edit_point: EditPoint) -> Option<EditPoint> {
        let (layer, clip) = self.locate(edit_point.clip)?;
        if edit_point.edge == Edge::Head {
            return Some(edit_point);
        }
        let next = self.layers[layer]
            .clips()
            .iter()
            .find(|next| self.joins(clip, next));
        Some(next.map_or(edit_point, |next| EditPoint::head(next.id())))
    }

    #[must_use]
    pub fn edit_points_among(&self, clips: &BTreeSet<ClipId>) -> Vec<EditPoint> {
        self.layers()
            .iter()
            .flat_map(|layer| layer.clips().windows(2))
            .filter_map(|pair| match pair {
                [before, after]
                    if clips.contains(&before.id())
                        && clips.contains(&after.id())
                        && self.joins(before, after) =>
                {
                    Some(EditPoint::head(after.id()))
                }
                _ => None,
            })
            .collect()
    }

    #[must_use]
    pub fn frozen_frames(&self, transition_span: &TransitionSpan<'_>) -> FrozenFrames {
        let out = transition_span
            .out
            .and_then(|clip| Some((clip, clip.media()?)));
        let out = out.map_or(0, |(clip, media)| {
            let frozen = clip.frame_reaching(self.media_frames(media));
            transition_span.span.end
                - frozen
                    .max(transition_span.cut)
                    .max(transition_span.span.start)
        });
        let into = transition_span.into.filter(|clip| clip.media().is_some());
        let into = into.map_or(0, |clip| {
            clip.frame_reaching(0)
                .min(transition_span.cut)
                .min(transition_span.span.end)
                - transition_span.span.start
        });
        FrozenFrames {
            out: out.max(0),
            into: into.max(0),
        }
    }
}
