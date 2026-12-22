use video_editor_project::{ClipId, Edit, EffectSlot};

use rikka_effects::Kind;

use super::Working;
use crate::order::{EffectStep, Retune};
use crate::time::Parsed;

pub(super) fn apply(working: &mut Working<'_>, step: &EffectStep) -> Parsed<()> {
    match step {
        EffectStep::Add { clips, effect } => {
            let name = rikka_assist_effects::name_of(effect.kind());
            for id in working.ids(clips)? {
                let mut effects = working.clip(id).effects().to_vec();
                effects.push(EffectSlot::new(effect.clone()));
                let slot = effects.len();
                restack(working, id, effects)?;
                let named = working.named(id);
                working.note(format!("added {name} as slot {slot} of {named}"));
            }
        }
        EffectStep::Set { clip, slot, retune } => {
            let id = working.id(clip)?;
            let clip = working.clip(id);
            let current = slotted(working, id, *slot)?;
            let retuned = match retune {
                Retune::Settings(params) => {
                    rikka_assist_effects::retuned(&current.effect, params.clone())?
                }
                Retune::Lookup(lookup) if lookup.kind() == current.effect.kind() => lookup.clone(),
                Retune::Lookup(_) => {
                    return Err(format!(
                        "`{}` takes a table only on {} slots",
                        rikka_assist_effects::TABLE,
                        rikka_assist_effects::name_of(Kind::ColorLookup)
                    ));
                }
            };
            let at = match clip.covers(working.playhead) {
                true => working.playhead,
                false => clip.start(),
            };
            let keyed = !current.tracks.is_empty();
            let effects = clip
                .retuned(*slot, retuned, at)
                .ok_or("the effect slot vanished")?;
            restack(working, id, effects)?;
            let named = working.named(id);
            working.note(format!(
                "retuned slot {} of {named}{}",
                slot + 1,
                match keyed {
                    true => format!(
                        "; its keyed knobs were keyed at {}",
                        working.clock().timecode(at)
                    ),
                    false => String::new(),
                }
            ));
        }
        EffectStep::Remove { clip, slot } => {
            let id = working.id(clip)?;
            slotted(working, id, *slot)?;
            let mut effects = working.clip(id).effects().to_vec();
            effects.remove(*slot);
            restack(working, id, effects)?;
            working.note(format!("removed slot {} of c{}", slot + 1, id.number()));
        }
        EffectStep::Move { clip, slot, to } => {
            let id = working.id(clip)?;
            slotted(working, id, *slot)?;
            let mut effects = working.clip(id).effects().to_vec();
            if *to >= effects.len() {
                return Err(format!(
                    "slot {} is past the last slot {}",
                    to + 1,
                    effects.len()
                ));
            }
            let moved = effects.remove(*slot);
            effects.insert(*to, moved);
            restack(working, id, effects)?;
            working.note(format!(
                "moved slot {} of c{} to {}",
                slot + 1,
                id.number(),
                to + 1
            ));
        }
        EffectStep::Enable { clip, slot, on } => {
            let id = working.id(clip)?;
            slotted(working, id, *slot)?;
            let mut effects = working.clip(id).effects().to_vec();
            effects[*slot].enabled = *on;
            restack(working, id, effects)?;
            working.note(format!(
                "{} slot {} of c{}",
                match on {
                    true => "enabled",
                    false => "disabled",
                },
                slot + 1,
                id.number()
            ));
        }
        EffectStep::Clear { clips } => {
            let ids = working.ids(clips)?;
            working.apply(&Edit::RemoveEffects(ids.clone()))?;
            working.note(format!(
                "removed every effect of {}",
                ids.iter()
                    .map(|id| format!("c{}", id.number()))
                    .collect::<Vec<String>>()
                    .join(", ")
            ));
        }
    }
    Ok(())
}

fn slotted(working: &Working<'_>, id: ClipId, slot: usize) -> Parsed<EffectSlot> {
    let effects = working.clip(id).effects();
    effects
        .get(slot)
        .cloned()
        .ok_or_else(|| match effects.len() {
            0 => format!("c{} has no effects", id.number()),
            count => format!("c{} has slots 1–{count}, not {}", id.number(), slot + 1),
        })
}

fn restack(working: &mut Working<'_>, clip: ClipId, effects: Vec<EffectSlot>) -> Parsed<()> {
    working.apply(&Edit::Effects { clip, effects })?;
    let start = working.clip(clip).start();
    working.show(start);
    Ok(())
}
