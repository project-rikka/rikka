use bytemuck::{Pod, Zeroable};
use rikka_physics_tailor::{Limb, MAX_STRAND_NODES};

pub(crate) const NONE: u32 = u32::MAX;
pub(crate) const SURFACE: f32 = 1.0;
pub(crate) const CONTACT_WORDS: u64 = 25;
pub(crate) const GEOMETRY_VECS: u64 = 5 * 8;
pub(crate) const BODY_CANDIDATES: u64 = 8;
pub(crate) const CLOTH_CANDIDATES: u64 = 4;
pub(crate) const SOLID_CANDIDATES: u64 = 4;
pub(crate) const PLANE_VECS: u64 = 3 * (BODY_CANDIDATES + SOLID_CANDIDATES + CLOTH_CANDIDATES);
pub(crate) const GOAL_VECS: u64 = 2;
pub(crate) const AIM_VECS: u64 = 7;
pub(crate) const TARGET_VECS: u64 = 2;
pub(crate) const NEAREST_WORDS: u64 = 5;
pub(crate) const RELIEF_STEP: f32 = 5.0e-5;
pub(crate) const RELIEF_LEVELS: u32 = 4096;
pub(crate) const STRAND: u32 = 1 << 31;
pub(crate) const LINK_YIELDS: u32 = 1 << 31;
pub(crate) const UNDER: u8 = 1;
pub(crate) const FOLLOWER: u8 = 2;
pub(crate) const SEAM: u8 = 4;
pub(crate) const PUSH_WORDS: u64 = 4;
pub(crate) const TANGLE_WORDS: u64 = 6;
pub(crate) const JUDGED_PER_GROUP: u64 = 128;
pub(crate) const NOT_A_SURFACE: u32 = u32::MAX;
const ARM_CODES: [u32; 2] = [3, 4];
const _: () =
    assert!(Limb::LeftArm as u32 + 1 == ARM_CODES[0] && Limb::RightArm as u32 + 1 == ARM_CODES[1]);

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct AnchorRecord {
    pub(crate) ids: [u32; 4],
    pub(crate) weights: [f32; 4],
    pub(crate) extra: [f32; 4],
    pub(crate) support: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct TraitRecord {
    pub(crate) a: [f32; 4],
    pub(crate) b: [f32; 4],
    pub(crate) c: [f32; 4],
    pub(crate) d: [u32; 4],
    pub(crate) e: [f32; 4],
    pub(crate) f: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct LinkRecord {
    pub(crate) other: u32,
    pub(crate) rest: f32,
    pub(crate) reduced_mass: f32,
    pub(crate) compliance: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct BendRecord {
    pub(crate) ids: [u32; 4],
    pub(crate) slots: [u32; 4],
    pub(crate) rest: [[f32; 4]; 4],
    pub(crate) damping: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct TetherRecord {
    pub(crate) anchor: u32,
    pub(crate) length: f32,
    pub(crate) padding: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct InfluenceRecord {
    pub(crate) triangle: u32,
    pub(crate) place: [f32; 3],
    pub(crate) offset: [f32; 4],
    pub(crate) directions: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct StrandRecord {
    pub(crate) strand_nodes: [u32; MAX_STRAND_NODES],
    pub(crate) weights: [f32; MAX_STRAND_NODES],
    pub(crate) offset: [f32; 4],
    pub(crate) directions: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct BindRecord {
    pub(crate) header: [u32; 4],
    pub(crate) target: [[u32; 4]; 10],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct StrandNodeRecord {
    pub(crate) ids: [u32; 4],
    pub(crate) tangent: [f32; 4],
    pub(crate) bitangent: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct PieceRecord {
    pub(crate) centre: [f32; 4],
    pub(crate) felt: [f32; 4],
    pub(crate) turn: [f32; 4],
    pub(crate) carried: [f32; 4],
    pub(crate) spin: [f32; 4],
    pub(crate) response: [f32; 4],
    pub(crate) flutter: [f32; 4],
    pub(crate) contact: [f32; 4],
    pub(crate) support: [f32; 4],
    pub(crate) layer_triangles: [u32; 4],
    pub(crate) grab: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct ColliderRecord {
    pub(crate) start: [f32; 4],
    pub(crate) end: [f32; 4],
    pub(crate) shape: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct FigureRecord {
    pub(crate) positions: u64,
    pub(crate) step_start: u64,
    pub(crate) rest: u64,
    pub(crate) traits: u64,
    pub(crate) triangles: u64,
    pub(crate) pieces: u64,
    pub(crate) body_from: u64,
    pub(crate) body_to: u64,
    pub(crate) body_triangles: u64,
    pub(crate) incident_starts: u64,
    pub(crate) incident: u64,
    pub(crate) step_motion: u64,
    pub(crate) substep_start: u64,
    pub(crate) substep_motion: u64,
    pub(crate) counts: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct SurfaceRecord {
    pub(crate) triangles: u64,
    pub(crate) body_triangles: u64,
    pub(crate) edges: u64,
    pub(crate) body_edges: u64,
    pub(crate) borders: u64,
    pub(crate) rest: u64,
    pub(crate) body_rest: u64,
    pub(crate) traits: u64,
    pub(crate) starts: u64,
    pub(crate) aims: u64,
    pub(crate) positions: u64,
    pub(crate) velocities: u64,
    pub(crate) held: u64,
    pub(crate) posed_from: u64,
    pub(crate) posed_to: u64,
    pub(crate) contacts: u64,
    pub(crate) geometry: u64,
    pub(crate) pieces: u64,
    pub(crate) step_start: u64,
    pub(crate) fastest: u64,
    pub(crate) normals: u64,
    pub(crate) padding: u64,
    pub(crate) counts: [u32; 4],
    pub(crate) bases: [u32; 4],
    pub(crate) grips: [f32; 4],
    pub(crate) pivot: [f32; 4],
    pub(crate) shift: [f32; 4],
    pub(crate) turn: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct JobRecord {
    pub(crate) positions: u64,
    pub(crate) velocities: u64,
    pub(crate) turns: u64,
    pub(crate) starts: u64,
    pub(crate) preds: u64,
    pub(crate) planes: u64,
    pub(crate) goals: u64,
    pub(crate) aims: u64,
    pub(crate) step_start: u64,
    pub(crate) targets_from: u64,
    pub(crate) targets_to: u64,
    pub(crate) rest: u64,
    pub(crate) traits: u64,
    pub(crate) trait_vecs: u64,
    pub(crate) offsets: u64,
    pub(crate) links: u64,
    pub(crate) bends: u64,
    pub(crate) child_items: u64,
    pub(crate) tethers: u64,
    pub(crate) plan: u64,
    pub(crate) triangles: u64,
    pub(crate) incident_starts: u64,
    pub(crate) incident: u64,
    pub(crate) normals: u64,
    pub(crate) pieces: u64,
    pub(crate) piece_vecs: u64,
    pub(crate) padding: u64,
    pub(crate) geometry: u64,
    pub(crate) contacts: u64,
    pub(crate) figures: u64,
    pub(crate) body_from: u64,
    pub(crate) body_to: u64,
    pub(crate) body_triangles: u64,
    pub(crate) body_rest: u64,
    pub(crate) colliders_from: u64,
    pub(crate) colliders_to: u64,
    pub(crate) planes_from: u64,
    pub(crate) planes_to: u64,
    pub(crate) cells: u64,
    pub(crate) items: u64,
    pub(crate) spheres: u64,
    pub(crate) large: u64,
    pub(crate) nearest: u64,
    pub(crate) step_motion: u64,
    pub(crate) grabbed: u64,
    pub(crate) grabs_from: u64,
    pub(crate) grabs_to: u64,
    pub(crate) followers: u64,
    pub(crate) range: [u32; 4],
    pub(crate) colours: [u32; 4],
    pub(crate) bends_range: [u32; 4],
    pub(crate) figure: [u32; 4],
    pub(crate) steps: [u32; 4],
    pub(crate) flags: [u32; 4],
    pub(crate) step: [f32; 4],
    pub(crate) gravity: [f32; 4],
    pub(crate) wind: [f32; 4],
}

const _: () = assert!(std::mem::offset_of!(JobRecord, range).is_multiple_of(16));

#[derive(Default)]
pub(crate) struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    pub(crate) fn section<T: Pod>(&mut self, items: &[T]) -> u64 {
        let at = self.bytes.len().next_multiple_of(16);
        self.bytes.resize(at, 0);
        self.bytes.extend_from_slice(bytemuck::cast_slice(items));
        at as u64
    }

    pub(crate) fn finish(mut self) -> Vec<u8> {
        let size = self.bytes.len().next_multiple_of(16).max(16);
        self.bytes.resize(size, 0);
        self.bytes
    }
}

pub(crate) fn limb_code(limb: Option<Limb>) -> u32 {
    limb.map_or(0, |limb| limb as u32 + 1)
}

pub(crate) fn octahedral(direction: glam::Vec3) -> [f32; 2] {
    let sum = direction.x.abs() + direction.y.abs() + direction.z.abs();
    if sum <= 1.0e-20 {
        return [0.0, 0.0];
    }
    let p = direction / sum;
    if p.z >= 0.0 {
        return [p.x, p.y];
    }
    let sign = |value: f32| if value >= 0.0 { 1.0 } else { -1.0 };
    [(1.0 - p.y.abs()) * sign(p.x), (1.0 - p.x.abs()) * sign(p.y)]
}
