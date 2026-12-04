use rikka_polymesh::Polymesh;

use crate::context::Context;
use crate::error::{Error, Result};
use crate::evaluators::{self, Scope};
use crate::modifier::{Modifier, Purpose};
use crate::note::NoteKind;
use crate::origins;

pub fn apply(mesh: &mut Polymesh, modifier: &Modifier, ctx: &dyn Context) -> Result<Vec<NoteKind>> {
    let name = || modifier.name.clone();
    if !modifier.show_viewport || evaluators::disabled(&modifier.kind, ctx).is_some() {
        return Err(Error::Disabled { name: name() });
    }
    let kind = modifier.modifier_type();
    if !mesh.shape_keys.is_empty() && !kind.is_non_geometrical() {
        return Err(Error::ShapeKeys { name: name() });
    }
    let mut result = mesh.clone();
    let notes = run(&mut result, modifier, ctx)?;
    if result.uv_maps.active.is_none() && !result.uv_maps.is_empty() {
        result.uv_maps.active = Some(0);
    }
    *mesh = result;
    Ok(notes)
}

fn run(mesh: &mut Polymesh, modifier: &Modifier, ctx: &dyn Context) -> Result<Vec<NoteKind>> {
    let original = match ctx.original_positions() {
        Some(positions) => positions.to_vec(),
        None => mesh.positions.clone(),
    };
    let mut scope = Scope::new(ctx, Purpose::Viewport, &original);
    let outcome = evaluators::run(&modifier.kind, mesh, &mut scope, None);
    origins::strip(mesh);
    match outcome {
        Ok(()) => Ok(scope.into_notes()),
        Err(reason) => Err(Error::Skipped {
            name: modifier.name.clone(),
            reason,
        }),
    }
}
