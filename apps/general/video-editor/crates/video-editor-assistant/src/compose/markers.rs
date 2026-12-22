use video_editor_project::{
    ClipId, Edit, Marker, MarkerChange, MarkerId, MarkerScope, Markers, Point,
};

use super::Working;
use crate::order::{ClipRef, MarkerLook, MarkerStep};
use crate::time::Parsed;

pub(super) fn apply(working: &mut Working<'_>, step: &MarkerStep) -> Parsed<()> {
    let clock = working.clock();
    match step {
        MarkerStep::Add { clip, at, look } => {
            let scope = scope(working, clip.as_ref())?;
            let at = at.frame(&clock)?;
            let marker = marked(
                working,
                scope,
                Marker::new(source(working, scope, at)?),
                look,
            )?;
            let applied = working.apply(&Edit::Marker {
                on: scope,
                change: MarkerChange::Add(marker),
            })?;
            working.note(format!(
                "added marker {} at {}",
                applied.marker.map_or(0, MarkerId::number),
                clock.stamp(at)
            ));
            working.show(at);
        }
        MarkerStep::Set {
            clip,
            marker,
            at,
            look,
        } => {
            let scope = scope(working, clip.as_ref())?;
            let id = MarkerId::from_number(*marker);
            let mut current = markers(working, scope)
                .get(id)
                .cloned()
                .ok_or_else(|| format!("there is no marker {marker} there"))?;
            if let Some(at) = at {
                current.at = source(working, scope, at.frame(&clock)?)?;
            }
            let changed = marked(working, scope, current, look)?;
            working.apply(&Edit::Marker {
                on: scope,
                change: MarkerChange::Set(id, changed),
            })?;
            working.note(format!("changed marker {marker}"));
        }
        MarkerStep::Remove { clip, marker } => {
            let scope = scope(working, clip.as_ref())?;
            working.apply(&Edit::Marker {
                on: scope,
                change: MarkerChange::Remove(MarkerId::from_number(*marker)),
            })?;
            working.note(format!("removed marker {marker}"));
        }
        MarkerStep::Clear { clip } => {
            let scope = scope(working, clip.as_ref())?;
            working.apply(&Edit::Marker {
                on: scope,
                change: MarkerChange::Clear,
            })?;
            working.note("cleared the markers".to_owned());
        }
        MarkerStep::MarkIn(at) => {
            let at = at.frame(&clock)?;
            working.apply(&Edit::Mark {
                point: Point::In,
                at,
            })?;
            working.note(format!("marked In at {}", clock.stamp(at)));
        }
        MarkerStep::MarkOut(at) => {
            let at = (at.frame(&clock)? - 1).max(0);
            working.apply(&Edit::Mark {
                point: Point::Out,
                at,
            })?;
            working.note(format!("marked Out on {}", clock.stamp(at)));
        }
        MarkerStep::ClearMarks => {
            working.apply(&Edit::ClearMarks)?;
            working.note("cleared In and Out".to_owned());
        }
    }
    Ok(())
}

fn scope(working: &Working<'_>, clip: Option<&ClipRef>) -> Parsed<MarkerScope> {
    Ok(match clip {
        Some(clip) => MarkerScope::Clip(working.id(clip)?),
        None => MarkerScope::Timeline,
    })
}

fn markers<'w>(working: &'w Working<'_>, scope: MarkerScope) -> &'w Markers {
    match scope {
        MarkerScope::Timeline => working.project.markers(),
        MarkerScope::Clip(id) => working.clip(id).markers(),
    }
}

fn source(working: &Working<'_>, scope: MarkerScope, at: i64) -> Parsed<i64> {
    match scope {
        MarkerScope::Timeline => Ok(at),
        MarkerScope::Clip(id) => clip_frame(working, id, at),
    }
}

fn clip_frame(working: &Working<'_>, id: ClipId, at: i64) -> Parsed<i64> {
    let clip = working.clip(id);
    match clip.covers(at) {
        true => Ok(clip.source_at(at)),
        false => Err(format!(
            "{} lies outside c{}",
            working.clock().timecode(at),
            id.number()
        )),
    }
}

fn marked(
    working: &Working<'_>,
    scope: MarkerScope,
    mut marker: Marker,
    look: &MarkerLook,
) -> Parsed<Marker> {
    if let Some(length) = &look.length {
        let frames = length.frames(working.project.rate())?.max(0);
        marker.length = match scope {
            MarkerScope::Timeline => frames,
            MarkerScope::Clip(id) => (frames as f64 * working.clip(id).speed()).round() as i64,
        };
    }
    if let Some(name) = &look.name {
        marker.name.clone_from(name);
    }
    if let Some(note) = &look.note {
        marker.note.clone_from(note);
    }
    if let Some(color) = look.color {
        marker.color = color;
    }
    Ok(marker)
}
