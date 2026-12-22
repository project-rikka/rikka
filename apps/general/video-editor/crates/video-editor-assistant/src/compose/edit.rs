use video_editor_project::{
    Appearance, Attribute, Clip, ClipId, Edge, Edit, EditPoint, Excerpt, Follow, Format, KeyFit,
    Redraw, Relink, Switch, Treatment,
};

use super::Working;
use crate::order::{AttributeKind, ClipRef, EditStep, Shift};
use crate::time::{Clock, Parsed, Span};

pub(super) fn apply(working: &mut Working<'_>, step: &EditStep) -> Parsed<()> {
    match step {
        EditStep::Lay {
            excerpts,
            at,
            layer,
            placing,
        } => {
            let mut clock = working.clock();
            if let Some(first) = excerpts.first() {
                clock.rate = working
                    .project
                    .format_with(&working.media(&first.media)?)
                    .rate;
            }
            let rate = clock.rate;
            let mut laid = Vec::with_capacity(excerpts.len());
            for excerpt in excerpts {
                let media = working.media(&excerpt.media)?;
                let source = Clock::of_media(rate, media.frames(rate));
                let span = Span {
                    from: excerpt.from.clone(),
                    to: excerpt.to.clone(),
                }
                .frames(&source)
                .map_err(|reason| format!("{}: {reason}", media.name()))?;
                laid.push(Excerpt {
                    media,
                    source: span,
                    streams: excerpt.streams,
                });
            }
            let at = at.frame(&clock)?;
            let applied = working.apply(&Edit::Lay {
                excerpts: laid,
                at,
                layer: *layer,
                placing: *placing,
            })?;
            let made = applied.selected.unwrap_or_default();
            for (id, excerpt) in made.iter().zip(excerpts) {
                working.label(excerpt.label.as_deref(), *id);
            }
            let named: Vec<String> = made.iter().map(|id| working.named(*id)).collect();
            working.note(format!("laid {}", named.join(", ")));
            working.show(at);
        }
        EditStep::Move {
            targets,
            shift,
            layers,
        } => {
            let clips = working.group(targets, Follow::Always)?;
            let first = working.clip(working.id(&targets.clips[0])?).start();
            let by = match shift {
                None => 0,
                Some(shift) => offset(working, shift, first)?,
            };
            working.apply(&Edit::Move {
                clips: clips.clone(),
                by,
                across: *layers,
            })?;
            moved(working, "moved", &clips);
        }
        EditStep::Trim {
            targets,
            edge,
            shift,
            ripple,
        } => {
            let clips = working.group(targets, Follow::Edge(*edge))?;
            let point = edge_of(working.clip(clips[0]), *edge);
            let by = offset(working, shift, point)?;
            let edit = match ripple {
                true => Edit::RippleTrim {
                    clips: clips.clone(),
                    edge: *edge,
                    by,
                },
                false => Edit::Trim {
                    clips: clips.clone(),
                    edge: *edge,
                    by,
                },
            };
            working.apply(&edit)?;
            moved(working, "trimmed", &clips);
        }
        EditStep::Roll {
            targets,
            edge,
            shift,
        } => {
            let clips = working.group(targets, Follow::Edge(*edge))?;
            let edit_points: Vec<EditPoint> = clips
                .iter()
                .map(|clip| EditPoint {
                    clip: *clip,
                    edge: *edge,
                })
                .collect();
            let point = edge_of(working.clip(clips[0]), *edge);
            let by = offset(working, shift, point)?;
            working.apply(&Edit::Roll { edit_points, by })?;
            moved(working, "rolled", &clips);
        }
        EditStep::Slip { targets, by } => {
            let clips = working.group(targets, Follow::SameMedia)?;
            let by = by.frames(working.project.rate())?;
            working.apply(&Edit::Slip {
                clips: clips.clone(),
                by,
            })?;
            moved(working, "slipped", &clips);
        }
        EditStep::Slide { targets, by } => {
            let clips = working.group(targets, Follow::SameSpan)?;
            let by = by.frames(working.project.rate())?;
            working.apply(&Edit::Slide {
                clips: clips.clone(),
                by,
            })?;
            moved(working, "slid", &clips);
        }
        EditStep::Split { targets, at } => {
            let at = at.frame(&working.clock())?;
            let clips = match targets {
                Some(targets) => working.group(targets, Follow::Always)?,
                None => working.project.clips_under(at),
            };
            let before = working.project.clips().count();
            working.apply(&Edit::Split { clips, at })?;
            let made = working.project.clips().count() - before;
            working.note(format!(
                "split {made} clip(s) at {}",
                working.clock().stamp(at)
            ));
            working.look(at);
            working.show(at);
        }
        EditStep::Delete { targets, ripple } => {
            let clips = working.group(targets, Follow::Always)?;
            let first = clips
                .iter()
                .map(|clip| working.clip(*clip).start())
                .min()
                .unwrap_or(0);
            let named: Vec<String> = clips.iter().map(|id| format!("c{}", id.number())).collect();
            let edit = match ripple {
                true => Edit::RippleDelete(clips),
                false => Edit::Delete(clips),
            };
            working.apply(&edit)?;
            working.note(format!(
                "deleted {}{}",
                named.join(", "),
                match ripple {
                    true => " and closed the gap where every layer was clear",
                    false => "",
                }
            ));
            working.look(first);
            working.show(first);
        }
        EditStep::Extract { spans } => {
            let clock = working.clock();
            let mut ranges = spans
                .iter()
                .map(|span| span.frames(&clock))
                .collect::<Parsed<Vec<_>>>()?;
            ranges.sort_by_key(|range| std::cmp::Reverse(range.start));
            let removed: i64 = ranges.iter().map(|range| range.end - range.start).sum();
            for pair in ranges.windows(2) {
                if pair[1].end > pair[0].start {
                    return Err(format!(
                        "the spans {}–{} and {}–{} overlap",
                        clock.timecode(pair[1].start),
                        clock.timecode(pair[1].end),
                        clock.timecode(pair[0].start),
                        clock.timecode(pair[0].end)
                    ));
                }
            }
            for range in &ranges {
                working.apply(&Edit::Extract(range.clone()))?;
            }
            working.note(format!(
                "extracted {} span(s), {} frames ({:.2} s) in all; later times moved earlier",
                ranges.len(),
                removed,
                clock.seconds(removed)
            ));
            let mut closed = 0;
            for range in ranges.iter().rev() {
                working.look(range.start - closed);
                closed += range.end - range.start;
            }
            if let Some(last) = ranges.last() {
                working.show(last.start);
            }
        }
        EditStep::Speed { targets, percent } => {
            let clips = working.group(targets, Follow::SameMedia)?;
            let speed = percent / 100.0;
            if !Treatment::SPEEDS.contains(&speed) {
                return Err(format!(
                    "{percent}% lies outside {}–{}%",
                    Treatment::SPEEDS.start() * 100.0,
                    Treatment::SPEEDS.end() * 100.0
                ));
            }
            let mut changes = Vec::with_capacity(clips.len());
            for id in &clips {
                let clip = working.clip(*id);
                let Some(treatment) = clip.treatment_at(clip.start()) else {
                    return Err(format!("c{} is no footage", id.number()));
                };
                changes.push((*id, Appearance::Footage(Treatment { speed, ..treatment })));
            }
            let at = working.clip(clips[0]).start();
            working.apply(&Edit::Redraw {
                changes,
                by: Redraw::Style,
                at,
            })?;
            moved(working, &format!("set {percent}% speed on"), &clips);
        }
        EditStep::Detach { clips } => {
            let clips = working.ids(clips)?;
            let applied = working.apply(&Edit::Detach(clips))?;
            let named: Vec<String> = applied
                .selected
                .unwrap_or_default()
                .iter()
                .map(|id| working.named(*id))
                .collect();
            working.note(format!(
                "separated picture from sound, linked: {}",
                named.join(", ")
            ));
        }
        EditStep::Link { clips } => {
            let clips = working.ids(clips)?;
            working.apply(&Edit::Link(clips.clone()))?;
            moved(working, "linked", &clips);
        }
        EditStep::Unlink { clips } => {
            let clips = working.ids(clips)?;
            working.apply(&Edit::Unlink(clips.clone()))?;
            moved(working, "unlinked", &clips);
        }
        EditStep::Layer {
            layer,
            shown,
            locked,
        } => {
            for (switch, on) in [(Switch::Shown, *shown), (Switch::Locked, *locked)] {
                if let Some(on) = on {
                    working.apply(&Edit::Set {
                        layer: *layer,
                        switch,
                        on,
                    })?;
                }
            }
            working.note(format!("layer {layer} set"));
        }
        EditStep::Copy {
            clips,
            at,
            layers,
            label,
        } => {
            let ids = working.ids(clips)?;
            let lowest = ids
                .iter()
                .filter_map(|id| working.project.locate(*id))
                .map(|(layer, _)| layer)
                .min()
                .unwrap_or_default();
            let layer = usize::try_from(lowest as i64 + i64::from(*layers))
                .map_err(|_| "there is no layer that far down".to_owned())?;
            let at = at.frame(&working.clock())?;
            let applied = working.apply(&Edit::Paste {
                pieces: working.project.pieces(&ids),
                at,
                layer,
            })?;
            let made = applied.selected.unwrap_or_default();
            if let Some(first) = made.first() {
                working.label(label.as_deref(), *first);
            }
            moved(working, "copied to", &made);
        }
        EditStep::Paste {
            from,
            clips,
            attributes,
            keys,
        } => paste(working, from, clips, attributes.as_deref(), *keys)?,
        EditStep::Replace { media, with } => {
            let held = working.media(media)?;
            let id = working
                .project
                .all_media()
                .find(|(_, known)| **known == held)
                .map(|(id, _)| id)
                .ok_or("the project does not use that media")?;
            let to = working.media(with)?;
            working.apply(&Edit::Relink(vec![Relink {
                media: id,
                to: to.clone(),
            }]))?;
            working.note(format!("{} now shows {}", held.name(), to.name()));
        }
        EditStep::Format {
            width,
            height,
            rate,
        } => {
            let from = working.project.format();
            let to = Format {
                rate: rate.unwrap_or(from.rate),
                width: width.unwrap_or(from.width),
                height: height.unwrap_or(from.height),
            };
            working.apply(&Edit::Reformat(to))?;
            working.note(format!(
                "the project is {}×{} at {} fps",
                to.width,
                to.height,
                rikka_prompt::number(to.rate.per_second())
            ));
        }
    }
    Ok(())
}

fn paste(
    working: &mut Working<'_>,
    from: &ClipRef,
    clips: &[ClipRef],
    asked: Option<&[AttributeKind]>,
    keys: KeyFit,
) -> Parsed<()> {
    let source = working.id(from)?;
    let onto = working.ids(clips)?;
    let piece = working
        .project
        .pieces(&[source])
        .pop()
        .ok_or("the clip cannot be copied")?;
    let attributes: Vec<Attribute> = working
        .project
        .pastable(&piece, &onto)
        .into_iter()
        .filter(|attribute| asked.is_none_or(|asked| asked.contains(&kind_of(*attribute))))
        .collect();
    if attributes.is_empty() {
        return Err(format!("{from} has none of these attributes that fit"));
    }
    working.apply(&Edit::PasteAttributes {
        from: Box::new(piece),
        onto: onto.clone(),
        attributes,
        keys,
    })?;
    moved(working, "pasted onto", &onto);
    Ok(())
}

fn kind_of(attribute: Attribute) -> AttributeKind {
    match attribute {
        Attribute::Placement => AttributeKind::Placement,
        Attribute::Picture => AttributeKind::Picture,
        Attribute::Speed => AttributeKind::Speed,
        Attribute::AnimationPresets => AttributeKind::AnimationPresets,
        Attribute::Effect(_) => AttributeKind::Effects,
        Attribute::Sound => AttributeKind::Sound,
        Attribute::Camera => AttributeKind::Camera,
    }
}

fn offset(working: &Working<'_>, shift: &Shift, from: i64) -> Parsed<i64> {
    match shift {
        Shift::By(by) => by.frames(working.project.rate()),
        Shift::To(to) => Ok(to.frame(&working.clock())? - from),
    }
}

fn edge_of(clip: &Clip, edge: Edge) -> i64 {
    match edge {
        Edge::Head => clip.start(),
        Edge::Tail => clip.end(),
    }
}

fn moved(working: &mut Working<'_>, done: &str, clips: &[ClipId]) {
    let named: Vec<String> = clips
        .iter()
        .filter(|id| working.project.locate(**id).is_some())
        .map(|id| working.named(*id))
        .collect();
    if let Some(first) = clips
        .iter()
        .filter_map(|id| working.project.locate(*id))
        .map(|(_, clip)| clip.start())
        .min()
    {
        working.show(first);
    }
    working.note(format!("{done} {}", named.join(", ")));
}
