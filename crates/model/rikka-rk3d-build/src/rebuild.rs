use rikka_mesh_modifiers::StackCache;
use rikka_rk3d::{
    Construction, Digest, Document, Hasher, ModifierOperation, PartRef, Result, Weights,
};
use rustc_hash::FxHashSet;

use crate::build::{Built, build};
use crate::{Note, Partner};

/// What bringing a document up to date did.
#[derive(Clone, Debug, Default)]
pub struct Rebuilt {
    pub parts: Vec<PartRef>,
    /// Parts whose lighter meshes no longer fitted and are gone.
    pub without_levels: Vec<PartRef>,
    pub notes: Vec<Note>,
}

/// Parts with modifiers, every one after the parts it is made from.
fn in_order(document: &Document) -> Vec<PartRef> {
    enum Visit {
        Enter(PartRef),
        Leave(PartRef),
    }
    let mut seen = FxHashSet::default();
    let mut ordered = Vec::new();
    for (place, _) in document.parts() {
        let mut waiting = vec![Visit::Enter(place)];
        while let Some(visit) = waiting.pop() {
            match visit {
                Visit::Leave(place) => ordered.push(place),
                Visit::Enter(place) => {
                    let construction = document
                        .part(&place)
                        .and_then(|part| part.construction.as_ref());
                    let Some(construction) = construction else {
                        continue;
                    };
                    if !seen.insert(place.clone()) {
                        continue;
                    }
                    waiting.push(Visit::Leave(place));
                    let operands = construction.modifiers.iter();
                    waiting.extend(
                        operands
                            .filter_map(|modifier| modifier.operation.part())
                            .map(|part| Visit::Enter(part.clone())),
                    );
                }
            }
        }
    }
    ordered
}

fn swaps_sides(construction: &Construction) -> bool {
    construction.modifiers.iter().any(
        |modifier| matches!(&modifier.operation, ModifierOperation::Mirror { axes, .. } if axes.x),
    )
}

/// What the finished mesh of a part depends on.
fn digest(
    document: &Document,
    place: &PartRef,
    construction: &Construction,
    partner: &Partner<'_>,
) -> Result<Digest> {
    let modifiers =
        serde_json::to_vec(&construction.modifiers).map_err(|source| rikka_rk3d::Error::Json {
            entry: format!("{place} modifiers"),
            source: source.into(),
        })?;
    let mut hasher = Hasher::new()
        .field(&modifiers)
        .field(&construction.cage.digest()?.0);
    if swaps_sides(construction) {
        let joints = construction.cage.weights.iter();
        for joint in joints.flat_map(|weights: &Weights| &weights.joints) {
            let other = partner(place, &joint.to_string()).unwrap_or_default();
            hasher = hasher.field(other.as_bytes());
        }
    }
    for modifier in &construction.modifiers {
        if let Some(part) = modifier
            .operation
            .part()
            .and_then(|part| document.part(part))
        {
            hasher = hasher.field(&part.mesh.digest()?.0);
        }
    }
    Ok(hasher.finish())
}

/// Whether the finished mesh of a part does not fit its cage and modifiers any more.
pub fn is_outdated(document: &Document, place: &PartRef, partner: &Partner<'_>) -> Result<bool> {
    let construction = document
        .part(place)
        .and_then(|part| part.construction.as_ref());
    match construction {
        Some(held) => Ok(held.built != Some(digest(document, place, held, partner)?)),
        None => Ok(false),
    }
}

/// Makes the finished mesh of every part anew whose cage, modifiers or operands changed.
pub fn rebuild(document: &mut Document, partner: &Partner<'_>) -> Result<Rebuilt> {
    let mut rebuilt = Rebuilt::default();
    for place in in_order(document) {
        let Some(construction) = document
            .part(&place)
            .and_then(|part| part.construction.as_ref())
        else {
            continue;
        };
        let wanted = digest(document, &place, construction, partner)?;
        if construction.built == Some(wanted) {
            continue;
        }
        let cage = construction.cage.to_polymesh();
        let made = build(
            document,
            &place,
            &cage,
            &construction.modifiers,
            partner,
            &mut StackCache::new(),
        );
        let Some(Built { mesh, notes, .. }) = made else {
            continue;
        };
        rebuilt.notes.extend(notes);
        if let Some(part) = document.part_mut(&place)
            && let Some(construction) = &mut part.construction
        {
            part.mesh = part.mesh.rebuilt(&construction.cage, &mesh);
            construction.built = Some(wanted);
            if !part.levels.is_empty() {
                part.levels.clear();
                rebuilt.without_levels.push(place.clone());
            }
        }
        rebuilt.parts.push(place);
    }
    Ok(rebuilt)
}
