use glam::Mat4;
use rikka_mesh_modifiers::{
    Array, Bevel, BevelLimitMethod, Boolean, BooleanOperation, Decimate, Lattice, LatticeGrid,
    Mirror, Modifier, ModifierKind, ObjectRef, Shrinkwrap, SmoothByAngle, Solidify, Subdivision,
    SubdivisionType, Triangulate, WeightedNormal, Weld, WrapMode,
};
use rikka_rk3d::{Axes, Combination, ModifierOperation, PartRef};

fn each(axes: Axes) -> [bool; 3] {
    [axes.x, axes.y, axes.z]
}

fn only(axis: usize, wanted: bool) -> [bool; 3] {
    std::array::from_fn(|index| wanted && index == axis)
}

/// One mirror for every axis, since only the one across the figure swaps left and right bones.
fn mirrors(axes: Axes, cut: Axes, flipped: Axes, merge: Option<f32>) -> Vec<ModifierKind> {
    let (axes, cut, flipped) = (each(axes), each(cut), each(flipped));
    let distance = merge.unwrap_or(0.0);
    (0..3)
        .filter(|&axis| axes[axis])
        .map(|axis| {
            ModifierKind::from(Mirror {
                use_axis: only(axis, true),
                use_bisect_axis: only(axis, cut[axis]),
                use_bisect_flip_axis: only(axis, flipped[axis]),
                use_mirror_merge: merge.is_some(),
                merge_threshold: distance,
                bisect_threshold: distance,
                use_mirror_vertex_groups: axis == 0,
                ..Mirror::default()
            })
        })
        .collect()
}

fn kinds(
    operation: &ModifierOperation,
    object: &dyn Fn(&PartRef) -> Option<ObjectRef>,
) -> Result<Vec<ModifierKind>, String> {
    let kind: ModifierKind = match operation {
        ModifierOperation::Mirror {
            axes,
            cut,
            flipped,
            merge,
        } => return Ok(mirrors(*axes, *cut, *flipped, *merge)),
        ModifierOperation::Subdivide { levels, smooth } => Subdivision {
            subdivision_type: match smooth {
                true => SubdivisionType::CatmullClark,
                false => SubdivisionType::Simple,
            },
            levels: *levels,
            ..Subdivision::default()
        }
        .into(),
        ModifierOperation::Thicken {
            thickness,
            offset,
            even,
            rim,
        } => Solidify {
            thickness: *thickness,
            offset: *offset,
            use_even_offset: *even,
            use_rim: *rim,
            ..Solidify::default()
        }
        .into(),
        ModifierOperation::Bevel {
            width,
            segments,
            profile,
            angle,
            harden,
        } => Bevel {
            width: *width,
            segments: *segments,
            profile: *profile,
            limit_method: match angle {
                Some(_) => BevelLimitMethod::Angle,
                None => BevelLimitMethod::Weight,
            },
            angle_limit: angle.unwrap_or(0.0).to_radians(),
            harden_normals: *harden,
            ..Bevel::default()
        }
        .into(),
        ModifierOperation::Repeat {
            count,
            offset,
            relative,
            merge,
        } => Array {
            count: *count,
            use_constant_offset: !relative,
            constant_offset_displace: *offset,
            use_relative_offset: *relative,
            relative_offset_displace: *offset,
            use_merge_vertices: merge.is_some(),
            merge_threshold: merge.unwrap_or(0.0),
            ..Array::default()
        }
        .into(),
        ModifierOperation::Combine { part, how } => Boolean {
            operation: match how {
                Combination::Union => BooleanOperation::Union,
                Combination::Difference => BooleanOperation::Difference,
                Combination::Intersection => BooleanOperation::Intersect,
            },
            object: object(part),
            ..Boolean::default()
        }
        .into(),
        ModifierOperation::Weld { distance } => Weld {
            merge_threshold: *distance,
            ..Weld::default()
        }
        .into(),
        ModifierOperation::Wrap {
            part,
            offset,
            outside_only,
        } => Shrinkwrap {
            target: object(part),
            offset: *offset,
            wrap_mode: match outside_only {
                true => WrapMode::Outside,
                false => WrapMode::OutsideSurface,
            },
            ..Shrinkwrap::default()
        }
        .into(),
        ModifierOperation::Lattice {
            center,
            turn,
            size,
            resolution,
            points,
        } => {
            let transform = Mat4::from_scale_rotation_translation(*size, *turn, *center);
            let resolution = resolution.map(|side| u16::try_from(side).unwrap_or(u16::MAX));
            let lattice = LatticeGrid::from_points(resolution, transform, points.clone())
                .map_err(|error| error.to_string())?;
            Lattice {
                lattice,
                strength: 1.0,
                vertex_group: String::new(),
                invert_vertex_group: false,
            }
            .into()
        }
        ModifierOperation::Simplify { share, symmetric } => Decimate {
            ratio: *share,
            use_symmetry: *symmetric,
            ..Decimate::default()
        }
        .into(),
        ModifierOperation::Triangulate => Triangulate::default().into(),
        ModifierOperation::SharpenEdges { angle } => SmoothByAngle {
            angle: angle.to_radians(),
            ..SmoothByAngle::default()
        }
        .into(),
        ModifierOperation::WeightNormals { keep_sharp } => WeightedNormal {
            keep_sharp: *keep_sharp,
            ..WeightedNormal::default()
        }
        .into(),
    };
    Ok(vec![kind])
}

/// The enabled modifiers as the evaluator takes them.
#[derive(Debug, Default)]
pub(crate) struct Stack {
    pub(crate) modifiers: Vec<Modifier>,
    /// Which modifier of the part each of them stands for.
    pub(crate) sources: Vec<usize>,
    pub(crate) refused: Vec<(usize, String)>,
}

impl Stack {
    pub(crate) fn new(
        modifiers: &[rikka_rk3d::Modifier],
        object: &dyn Fn(&PartRef) -> Option<ObjectRef>,
    ) -> Stack {
        let mut stack = Stack::default();
        for (source, modifier) in modifiers.iter().enumerate() {
            if !modifier.enabled {
                continue;
            }
            match kinds(&modifier.operation, object) {
                Ok(kinds) => {
                    for kind in kinds {
                        stack
                            .modifiers
                            .push(Modifier::new(modifier.name.clone(), kind));
                        stack.sources.push(source);
                    }
                }
                Err(reason) => stack.refused.push((source, reason)),
            }
        }
        stack
    }
}
