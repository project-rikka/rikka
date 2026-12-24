use rikka_mesh_modifiers::{Evaluated, NoteKind, Origins, Purpose, StackCache, evaluate_cached};
use rikka_polymesh::{Polymesh, ShapeKey};
use rikka_rk3d::{Document, Key, Modifier, PartRef};

use crate::groups::Sides;
use crate::operand::Surroundings;
use crate::stack::Stack;
use crate::{Note, Partner};

/// A finished shape.
#[derive(Clone, Debug)]
pub struct Built {
    pub mesh: Polymesh,
    /// Which points, edges and faces of the cage the finished ones come from.
    pub origins: Origins,
    pub notes: Vec<Note>,
}

fn is_joined_alike(one: &Polymesh, other: &Polymesh) -> bool {
    one.point_count() == other.point_count()
        && one.face_offsets == other.face_offsets
        && one.corner_verts == other.corner_verts
}

fn told(kind: &NoteKind) -> Option<String> {
    match kind {
        NoteKind::FaceCount(_)
        | NoteKind::ManifoldSolverAsExact
        | NoteKind::MaterialSlots(_)
        | NoteKind::Skipped(rikka_mesh_modifiers::SkipReason::Hidden(_)) => None,
        kind => Some(kind.to_string()),
    }
}

/// Applies modifiers to a cage of the part at `place`. The parts they name are taken as the
/// document shows them. Answers nothing when there is no such part.
#[must_use]
pub fn build(
    document: &Document,
    place: &PartRef,
    cage: &Polymesh,
    modifiers: &[Modifier],
    partner: &Partner<'_>,
    cache: &mut StackCache,
) -> Option<Built> {
    let part = document.part(place)?;
    let mut cage = cage.clone();
    let sides = Sides::pair(&mut cage, &|name| partner(place, name));
    let uv_map = cage.uv_maps.names.first().cloned();
    let around = Surroundings::new(document, place, part, uv_map, sides);
    let stack = Stack::new(modifiers, &|part| around.object(part));
    let mut run = |cage: &Polymesh| {
        evaluate_cached(cage, &stack.modifiers, &around, Purpose::Viewport, cache)
    };
    let Evaluated {
        mut mesh,
        origins,
        notes,
        ..
    } = run(&cage);
    let note = |modifier: &Key, reason: String| Note {
        part: place.clone(),
        modifier: modifier.clone(),
        reason,
    };
    let mut found: Vec<Note> = stack
        .refused
        .iter()
        .map(|(source, reason)| note(&modifiers[*source].key, reason.clone()))
        .collect();
    found.extend(notes.iter().filter_map(|held| {
        let source = stack.sources[held.modifier];
        Some(note(&modifiers[source].key, told(&held.kind)?))
    }));
    if let Some(last) = stack.sources.last()
        && bend(&cage, &mut mesh, &mut run) > 0
    {
        let reason = "morphs that change how the result joins together are only followed roughly";
        found.push(note(&modifiers[*last].key, reason.to_owned()));
    }
    around.sides.decode(&mut mesh);
    Some(Built {
        mesh,
        origins,
        notes: found,
    })
}

/// Makes every morph of the finished mesh from the bent cage. Answers how many bend the result
/// into one that joins together otherwise; those keep the shape the modifiers carried over.
fn bend(
    cage: &Polymesh,
    mesh: &mut Polymesh,
    run: &mut dyn FnMut(&Polymesh) -> Evaluated,
) -> usize {
    if cage.shape_keys.is_empty() {
        return 0;
    }
    let carried = std::mem::take(&mut mesh.shape_keys);
    let mut straight = cage.clone();
    straight.shape_keys = Default::default();
    let mut unlike = 0;
    for (index, key) in cage.shape_keys.keys.iter().enumerate() {
        let positions = if index == 0 {
            mesh.positions.clone()
        } else {
            straight.positions.clone_from(&key.positions);
            let bent = run(&straight).mesh;
            match is_joined_alike(&bent, mesh) {
                true => bent.positions,
                false => {
                    unlike += 1;
                    let carried = carried.keys.get(index).map(|key| &key.positions);
                    carried
                        .filter(|positions| positions.len() == mesh.point_count())
                        .unwrap_or(&mesh.positions)
                        .clone()
                }
            }
        };
        mesh.shape_keys.add(ShapeKey {
            positions,
            ..key.clone()
        });
    }
    unlike
}
