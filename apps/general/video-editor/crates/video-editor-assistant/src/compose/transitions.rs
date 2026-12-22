use rikka_effects::Scale;
use video_editor_project::{Edit, EditPoint, Transition, TransitionKind, TransitionKnob};

use super::Working;
use crate::order::TransitionStep;
use crate::time::Parsed;
use crate::vocabulary::{DIRECTIONS, EDGES, KNOBS, TRANSITIONS};

fn offered(kind: TransitionKind, knob: TransitionKnob) -> Parsed<Scale> {
    match kind.knobs().contains(&knob) {
        true => knob
            .scale(kind)
            .ok_or_else(|| format!("`{}` has no scale", KNOBS.name(knob))),
        false => Err(format!(
            "`{}` has no `{}`",
            TRANSITIONS.name(kind),
            KNOBS.name(knob)
        )),
    }
}

pub(super) fn apply(working: &mut Working<'_>, step: &TransitionStep) -> Parsed<()> {
    match step {
        TransitionStep::Set {
            clip,
            edge,
            kind,
            length,
            align,
            direction,
            ease,
            tuning,
            sound,
        } => {
            let id = working.id(clip)?;
            let asked = EditPoint {
                clip: id,
                edge: *edge,
            };
            let edit_point = working.project.canonical_edit_point(asked).unwrap_or(asked);
            let rate = working.project.rate();
            let mut transition = match working.project.transition(edit_point) {
                Some(current) => current.with_kind(*kind),
                None => Transition::new(*kind, rate),
            };
            if let Some(length) = length {
                transition = transition.with_length(length.positive(rate)?);
            }
            if let Some(align) = align {
                transition = transition.with_alignment(*align);
            }
            if let Some(direction) = direction {
                if !kind.directions().contains(direction) {
                    let offered: Vec<&str> = kind
                        .directions()
                        .iter()
                        .map(|direction| DIRECTIONS.name(*direction))
                        .collect();
                    return Err(match offered.is_empty() {
                        true => format!("`{}` takes no direction", TRANSITIONS.name(*kind)),
                        false => {
                            format!("`{}` goes {}", TRANSITIONS.name(*kind), offered.join(", "))
                        }
                    });
                }
                transition.direction = *direction;
            }
            if let Some(easing) = ease {
                transition.easing = *easing;
            }
            let scalars = [
                (TransitionKnob::Amount, tuning.amount),
                (TransitionKnob::Softness, tuning.softness),
                (TransitionKnob::Blur, tuning.blur),
                (TransitionKnob::Size, tuning.size),
                (TransitionKnob::Shutter, tuning.shutter),
            ];
            for (knob, value) in scalars {
                let Some(value) = value else {
                    continue;
                };
                let scale = offered(*kind, knob)?;
                if !scale.range.contains(&value) {
                    return Err(format!(
                        "`{}` {value} lies outside {}–{}",
                        KNOBS.name(knob),
                        scale.range.start(),
                        scale.range.end()
                    ));
                }
                let tuning = &mut transition.tuning;
                match knob {
                    TransitionKnob::Amount => tuning.amount = value,
                    TransitionKnob::Softness => tuning.softness = value,
                    TransitionKnob::Blur => tuning.blur = value,
                    TransitionKnob::Size => tuning.size = value,
                    TransitionKnob::Shutter => tuning.shutter = value,
                    TransitionKnob::Tint => {}
                }
            }
            if let Some(tint) = tuning.tint {
                if !kind.knobs().contains(&TransitionKnob::Tint) {
                    return Err(format!("`{}` has no `tint`", TRANSITIONS.name(*kind)));
                }
                transition.tuning.tint = tint;
            }
            if let Some(sound) = sound {
                transition.sound = *sound;
            }
            working.apply(&Edit::Transitions {
                edit_points: vec![edit_point],
                transition: Some(transition),
            })?;
            let clock = working.clock();
            let named = working.named(id);
            working.note(format!(
                "set {} on the {} of {named}, {} frames ({:.2} s)",
                TRANSITIONS.name(*kind),
                EDGES.name(*edge),
                transition.length(),
                clock.seconds(transition.length())
            ));
            let shown = working.project.clip_edge(edit_point);
            working.look(shown);
            working.show(shown);
        }
        TransitionStep::Remove { clip, edge } => {
            let id = working.id(clip)?;
            let asked = EditPoint {
                clip: id,
                edge: *edge,
            };
            let edit_point = working.project.canonical_edit_point(asked).unwrap_or(asked);
            working.apply(&Edit::Transitions {
                edit_points: vec![edit_point],
                transition: None,
            })?;
            working.note(format!(
                "removed the transition on the {} of c{}",
                EDGES.name(*edge),
                id.number()
            ));
        }
    }
    Ok(())
}

trait EdgeFrame {
    fn clip_edge(&self, edit_point: EditPoint) -> i64;
}

impl EdgeFrame for video_editor_project::Project {
    fn clip_edge(&self, edit_point: EditPoint) -> i64 {
        self.locate(edit_point.clip)
            .map_or(0, |(_, clip)| match edit_point.edge {
                video_editor_project::Edge::Head => clip.start(),
                video_editor_project::Edge::Tail => clip.end(),
            })
    }
}
