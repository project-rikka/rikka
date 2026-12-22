mod animate;
mod edit;
mod effects;
mod items;
mod markers;
mod sound;
mod transitions;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use video_editor_project::{
    Applied, Clip, ClipId, Edit, Follow, Media, Project, Streams, Timecode,
};

use crate::order::{Change, ClipRef, EditOrder, EditStep, MediaRef, SoundStep, Targets};
use crate::time::{Clock, Parsed};

const MOST_CHANGED: usize = 12;

#[derive(Clone, Debug, Default)]
pub struct Provided {
    pub media: HashMap<PathBuf, Media>,
    pub loudness: HashMap<ClipRef, Option<f32>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Needs {
    pub paths: Vec<PathBuf>,
    pub loudness: Vec<ClipRef>,
}

#[derive(Clone, Debug)]
pub struct Composed {
    pub project: Project,
    pub notes: Vec<String>,
    pub selected: Vec<ClipId>,
    pub frame: Option<i64>,
    pub changed: Vec<i64>,
}

#[must_use]
pub fn needs(project: &Project, order: &EditOrder) -> Needs {
    let mut needs = Needs::default();
    let mut probe = |media: &MediaRef| {
        if let MediaRef::Path(path) = media
            && media.find(project).is_none()
            && !needs.paths.contains(path)
        {
            needs.paths.push(path.clone());
        }
    };
    let changes = || order.steps.iter().flat_map(|step| &step.changes);
    for change in changes() {
        match change {
            Change::Edit(EditStep::Lay { excerpts, .. }) => {
                excerpts.iter().for_each(|excerpt| probe(&excerpt.media));
            }
            Change::Edit(EditStep::Replace { with, .. }) => probe(with),
            _ => {}
        }
    }
    needs.loudness = changes()
        .filter_map(|change| match change {
            Change::Sound(SoundStep::Normalize { clips, .. }) => Some(clips),
            _ => None,
        })
        .flatten()
        .filter(|clip| matches!(clip, ClipRef::Id(_)))
        .cloned()
        .collect();
    needs
}

pub fn compose(
    project: &Project,
    playhead: i64,
    order: &EditOrder,
    provided: &Provided,
) -> Parsed<Composed> {
    let mut working = Working {
        project: project.clone(),
        playhead,
        provided,
        labels: HashMap::new(),
        notes: Vec::new(),
        selected: Vec::new(),
        frame: None,
        looks: Vec::new(),
    };
    for (index, step) in order.steps.iter().enumerate() {
        for change in &step.changes {
            match change {
                Change::Edit(step) => edit::apply(&mut working, step),
                Change::Item(step) => items::apply(&mut working, step),
                Change::Effect(step) => effects::apply(&mut working, step),
                Change::Animate(step) => animate::apply(&mut working, step),
                Change::Transition(step) => transitions::apply(&mut working, step),
                Change::Sound(step) => sound::apply(&mut working, step),
                Change::Marker(step) => markers::apply(&mut working, step),
            }
            .map_err(|reason| format!("step {} ({}): {reason}", index + 1, step.op))?;
        }
    }
    Ok(Composed {
        changed: changed_frames(project, &working),
        project: working.project,
        notes: working.notes,
        selected: working.selected,
        frame: working.frame,
    })
}

fn changed_frames(before: &Project, working: &Working<'_>) -> Vec<i64> {
    let now = &working.project;
    let last = (now.end() - 1).max(0);
    let mut frames: Vec<i64> = now
        .clips()
        .filter(|(_, clip)| clip.streams() != Some(Streams::Sound))
        .filter(|(layer, clip)| {
            before
                .locate(clip.id())
                .is_none_or(|(held_on, held)| held_on != *layer || held != *clip)
        })
        .map(|(_, clip)| (clip.start() + clip.end()) / 2)
        .chain(working.looks.iter().copied())
        .map(|frame| frame.clamp(0, last))
        .collect();
    frames.sort_unstable();
    frames.dedup();
    if frames.is_empty() {
        frames.extend(working.frame.map(|frame| frame.clamp(0, last)));
    }
    let count = frames.len();
    match count > MOST_CHANGED {
        true => (0..MOST_CHANGED)
            .map(|index| frames[index * (count - 1) / (MOST_CHANGED - 1)])
            .collect(),
        false => frames,
    }
}

pub(crate) struct Working<'a> {
    project: Project,
    playhead: i64,
    provided: &'a Provided,
    labels: HashMap<Arc<str>, ClipId>,
    notes: Vec<String>,
    selected: Vec<ClipId>,
    frame: Option<i64>,
    looks: Vec<i64>,
}

impl Working<'_> {
    fn clock(&self) -> Clock {
        let mut clock = Clock::of_project(&self.project, self.playhead);
        if !self.labels.is_empty() {
            let clips = Arc::make_mut(&mut clock.clips);
            for (label, id) in &self.labels {
                if let Some((_, clip)) = self.project.locate(*id) {
                    clips.insert(ClipRef::Label(Arc::clone(label)), clip.span());
                }
            }
        }
        clock
    }

    fn label(&mut self, label: Option<&str>, id: ClipId) {
        if let Some(label) = label {
            self.labels.insert(Arc::from(label), id);
        }
    }

    fn look(&mut self, frame: i64) {
        self.looks.push(frame);
    }

    fn loudness(&self, clip: &ClipRef) -> Parsed<Option<f32>> {
        match self.provided.loudness.get(clip) {
            Some(measured) => Ok(*measured),
            None => Err(format!(
                "{clip} is made in this call and not measured yet; normalize it in the next one"
            )),
        }
    }

    fn apply(&mut self, edit: &Edit) -> Parsed<Applied> {
        let (project, applied) = self
            .project
            .apply(edit)
            .map_err(|error| error.to_string())?;
        self.project = project;
        if let Some(selected) = &applied.selected
            && !selected.is_empty()
        {
            self.selected = selected.clone();
        }
        Ok(applied)
    }

    fn note(&mut self, note: String) {
        self.notes.push(note);
    }

    fn show(&mut self, frame: i64) {
        self.frame = Some(frame);
    }

    fn id(&self, clip: &ClipRef) -> Parsed<ClipId> {
        let id = match clip {
            ClipRef::Id(id) => ClipId::from_number(*id),
            ClipRef::Label(label) => *self
                .labels
                .get(label)
                .ok_or_else(|| format!("no earlier step of this call made a clip `as` {clip}"))?,
        };
        match self.project.locate(id) {
            Some(_) => Ok(id),
            None => Err(format!("there is no clip {clip}; read the project again")),
        }
    }

    fn ids(&self, clips: &[ClipRef]) -> Parsed<Vec<ClipId>> {
        let mut ids = Vec::with_capacity(clips.len());
        for clip in clips {
            let id = self.id(clip)?;
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        Ok(ids)
    }

    fn clip(&self, id: ClipId) -> &Clip {
        self.project
            .locate(id)
            .map(|(_, clip)| clip)
            .expect("ids are checked before use")
    }

    fn group(&self, targets: &Targets, follow: Follow) -> Parsed<Vec<ClipId>> {
        let requested = self.ids(&targets.clips)?;
        Ok(match targets.alone {
            true => requested,
            false => self.project.partners(&requested, follow),
        })
    }

    fn media(&self, media: &MediaRef) -> Parsed<Media> {
        if let Some(found) = media.find(&self.project) {
            return Ok(found.clone());
        }
        match media {
            MediaRef::Id(number) => Err(format!("there is no media m{number}")),
            MediaRef::Path(path) => self
                .provided
                .media
                .get(path)
                .cloned()
                .ok_or_else(|| format!("{} could not be read as footage", path.display())),
        }
    }

    fn named(&self, id: ClipId) -> String {
        let clip = self.clip(id);
        let timecode = |frame| Timecode::from_frame(frame, self.project.rate());
        format!(
            "c{} on layer {} at {}–{}",
            id.number(),
            self.project.locate(id).map_or(0, |(layer, _)| layer),
            timecode(clip.start()),
            timecode(clip.end())
        )
    }
}
