use std::ops::Range;

use video_editor_project::{
    Appearance, ClipId, Edit, Fade, Follow, KeyChange, Mix, MixField, Property, Redraw, Treatment,
    Value,
};

use super::Working;
use crate::order::{Ducking, SoundStep};
use crate::time::Parsed;

const VOLUME: Property = Property::Mix(MixField::Volume);

pub(super) fn apply(working: &mut Working<'_>, step: &SoundStep) -> Parsed<()> {
    match step {
        SoundStep::Level {
            targets,
            volume,
            pan,
            mute,
            fade_in,
            fade_out,
            shape,
        } => {
            let clips = working.group(targets, Follow::Always)?;
            let clips: Vec<ClipId> = clips
                .into_iter()
                .filter(|id| working.project.has_sound(working.clip(*id)))
                .collect();
            if clips.is_empty() {
                return Err("none of these clips carries sound".to_owned());
            }
            let rate = working.project.rate();
            let fade = |length: &Option<crate::time::Length>, current: Fade| -> Parsed<Fade> {
                Ok(Fade {
                    length: match length {
                        Some(length) => length.frames(rate)?.max(0),
                        None => current.length,
                    },
                    shape: shape.unwrap_or(current.shape),
                })
            };
            for id in &clips {
                if volume.is_some() {
                    unkeyed(working, *id, MixField::Volume)?;
                }
                if pan.is_some() {
                    unkeyed(working, *id, MixField::Pan)?;
                }
                let treatment = treatment(working, *id)?;
                let mix = Mix {
                    volume: volume.unwrap_or(treatment.mix.volume),
                    pan: pan.unwrap_or(treatment.mix.pan),
                    muted: mute.unwrap_or(treatment.mix.muted),
                    fade_in: fade(fade_in, treatment.mix.fade_in)?,
                    fade_out: fade(fade_out, treatment.mix.fade_out)?,
                };
                if !Mix::VOLUMES.contains(&mix.volume) {
                    return Err(format!(
                        "volume {}% lies outside 0–{}%",
                        mix.volume * 100.0,
                        Mix::VOLUMES.end() * 100.0
                    ));
                }
                redraw(working, *id, Treatment { mix, ..treatment })?;
            }
            let named: Vec<String> = clips.iter().map(|id| working.named(*id)).collect();
            working.note(format!("set the sound of {}", named.join(", ")));
        }
        SoundStep::Normalize { clips, lufs } => {
            for clip in clips {
                let id = working.id(clip)?;
                if !working.project.has_sound(working.clip(id)) {
                    return Err(format!("c{} carries no sound", id.number()));
                }
                unkeyed(working, id, MixField::Volume)?;
                let Some(measured) = working.loudness(clip)? else {
                    working.note(format!("c{} is silent; its level stays", id.number()));
                    continue;
                };
                let wanted = 10f32.powf((lufs - measured) / 20.0);
                let volume = wanted.clamp(*Mix::VOLUMES.start(), *Mix::VOLUMES.end());
                let treatment = treatment(working, id)?;
                redraw(
                    working,
                    id,
                    Treatment {
                        mix: Mix {
                            volume,
                            ..treatment.mix
                        },
                        ..treatment
                    },
                )?;
                let reached = measured + 20.0 * volume.max(f32::EPSILON).log10();
                working.note(format!(
                    "c{} measured {measured:.1} LUFS; volume {:.0}% brings it to {reached:.1} LUFS{}",
                    id.number(),
                    volume * 100.0,
                    match (volume - wanted).abs() > 1e-3 {
                        true => " (the most the volume allows)",
                        false => "",
                    }
                ));
            }
        }
        SoundStep::Duck {
            clips,
            under,
            by,
            ramp,
        } => {
            let ramp = ramp.frames(working.project.rate())?.max(0);
            let spoken = spoken(working, under)?;
            let factor = 10f32.powf(by / 20.0);
            for clip in clips {
                let id = working.id(clip)?;
                if !working.project.has_sound(working.clip(id)) {
                    return Err(format!("c{} carries no sound", id.number()));
                }
                unkeyed(working, id, MixField::Volume)?;
                let (start, end) = {
                    let clip = working.clip(id);
                    (clip.start(), clip.end())
                };
                let base = treatment(working, id)?.mix.volume;
                let ducked = (base * factor).clamp(*Mix::VOLUMES.start(), *Mix::VOLUMES.end());
                let keys = ducking_keys(&spoken, start..end, ramp, base, ducked);
                if keys.is_empty() {
                    working.note(format!("nothing speaks under c{}", id.number()));
                    continue;
                }
                for (at, volume) in &keys {
                    working.apply(&Edit::Key {
                        clip: id,
                        property: VOLUME,
                        change: KeyChange::Add { at: *at },
                    })?;
                    working.apply(&Edit::Key {
                        clip: id,
                        property: VOLUME,
                        change: KeyChange::Value {
                            at: *at,
                            value: Value::Scalar(*volume),
                        },
                    })?;
                }
                working.note(format!(
                    "ducked c{} by {by} dB under speech with {} volume keys",
                    id.number(),
                    keys.len()
                ));
            }
        }
    }
    Ok(())
}

fn treatment(working: &Working<'_>, id: ClipId) -> Parsed<Treatment> {
    let clip = working.clip(id);
    clip.treatment_at(clip.start())
        .ok_or_else(|| format!("c{} is no footage", id.number()))
}

fn unkeyed(working: &Working<'_>, id: ClipId, field: MixField) -> Parsed<()> {
    match working.clip(id).is_keyed(&Property::Mix(field)) {
        true => Err(format!(
            "the {} of c{} is keyed; change its keys, or remove them with `animate.unkey`, first",
            match field {
                MixField::Volume => "volume",
                MixField::Pan => "pan",
            },
            id.number()
        )),
        false => Ok(()),
    }
}

fn redraw(working: &mut Working<'_>, id: ClipId, treatment: Treatment) -> Parsed<()> {
    let at = working.clip(id).start();
    working.apply(&Edit::Redraw {
        changes: vec![(id, Appearance::Footage(treatment))],
        by: Redraw::Style,
        at,
    })?;
    working.show(at);
    Ok(())
}

fn spoken(working: &Working<'_>, under: &Ducking) -> Parsed<Vec<Range<i64>>> {
    let mut spans: Vec<Range<i64>> = match under {
        Ducking::Clips(clips) => working
            .ids(clips)?
            .into_iter()
            .map(|id| working.clip(id).span())
            .collect(),
        Ducking::Layers(layers) => working
            .project
            .clips()
            .filter(|(layer, clip)| layers.contains(layer) && working.project.has_sound(clip))
            .map(|(_, clip)| clip.span())
            .collect(),
    };
    spans.sort_by_key(|span| span.start);
    let mut merged: Vec<Range<i64>> = Vec::with_capacity(spans.len());
    for span in spans {
        match merged.last_mut() {
            Some(last) if span.start <= last.end => last.end = last.end.max(span.end),
            _ => merged.push(span),
        }
    }
    Ok(merged)
}

fn ducking_keys(
    spoken: &[Range<i64>],
    clip: Range<i64>,
    ramp: i64,
    base: f32,
    ducked: f32,
) -> Vec<(i64, f32)> {
    let mut spans: Vec<Range<i64>> = Vec::new();
    for span in spoken {
        let start = span.start.max(clip.start);
        let end = span.end.min(clip.end);
        if start >= end {
            continue;
        }
        match spans.last_mut() {
            Some(last) if start - last.end <= ramp * 2 => last.end = end,
            _ => spans.push(start..end),
        }
    }
    let last = clip.end - 1;
    let mut keys: Vec<(i64, f32)> = Vec::new();
    for span in spans {
        let points = [
            (span.start - ramp, base),
            (span.start, ducked),
            (span.end - 1, ducked),
            (span.end - 1 + ramp, base),
        ];
        for (at, volume) in points {
            let at = at.clamp(clip.start, last);
            match keys.last_mut() {
                Some((before, value)) if *before >= at => *value = volume,
                _ => keys.push((at, volume)),
            }
        }
    }
    keys
}
