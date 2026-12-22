use glam::Vec3;
use rikka_physics_tailor::{
    Anchor, BindTarget, BodyShape, BodyVertex, ClothAsset, EdgeKind, Frame, Influence, Limb, Piece,
    PieceKind, StrandBinding, Style, particle_normals,
};

use crate::layout::chain::ABSENT;
use crate::layout::records::{
    AnchorRecord, BendRecord, BindRecord, FOLLOWER, InfluenceRecord, LINK_YIELDS, LinkRecord, NONE,
    RELIEF_LEVELS, RELIEF_STEP, SEAM, STRAND, SURFACE, StrandNodeRecord, StrandRecord,
    TetherRecord, TraitRecord, UNDER, Writer, limb_code, octahedral,
};
use crate::layout::topology::Topology;

const FRAME_RATE: f32 = 60.0;
const STRETCH_STIFFNESS: f32 = 4.0e6;
const STRETCH_DECADES: f32 = 4.0;
const SHEAR_SHARE: f32 = 0.5;
const LATERAL_SHARE: f32 = 0.75;
const SOFTEST_COMPRESSION: f32 = 36.0;
const COMPRESSION_DECADES: f32 = 4.0;
const SOFTEST_RIGIDITY: f32 = 1.0e-6;
const RIGIDITY_DECADES: f32 = 4.0;
const SOFTEST_STRAND_BEND: f32 = 100.0;
const STRAND_BEND_DECADES: f32 = 4.0;
const STIFFEST_BEND: f32 = 1.0e7;
const THINNEST_HINGE: f32 = 1.0e-4;
const MOST_SHARE: f32 = 0.99;
const OFF: f32 = -1.0;
const NEAREST_GAP: f32 = 0.001;
const TETHER_SLACK: f32 = 1.0e-3;
const BACKSTOP_INSET: f32 = 0.005;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sections {
    pub(crate) rest: u64,
    pub(crate) anchors: u64,
    pub(crate) traits: u64,
    pub(crate) offsets: u64,
    pub(crate) links: u64,
    pub(crate) bends: u64,
    pub(crate) child_items: u64,
    pub(crate) tethers: u64,
    pub(crate) plan: u64,
    pub(crate) followers: u64,
    pub(crate) triangles: u64,
    pub(crate) incident_starts: u64,
    pub(crate) incident: u64,
    pub(crate) binds: u64,
    pub(crate) strand_nodes: u64,
    pub(crate) absorb_starts: u64,
    pub(crate) absorb: u64,
    pub(crate) body_rest: u64,
    pub(crate) body_joints: u64,
    pub(crate) body_weights: u64,
    pub(crate) body_triangles: u64,
    pub(crate) edges: u64,
    pub(crate) body_edges: u64,
    pub(crate) borders: u64,
}

pub(crate) fn bake(
    topology: &Topology,
    asset: &ClothAsset,
    styles: &[Style],
) -> (Vec<u8>, Sections) {
    let mut writer = Writer::default();
    let rest: Vec<[f32; 4]> = topology
        .order
        .iter()
        .map(|&(piece, particle)| {
            let piece = &asset.pieces[piece];
            let described = &piece.particles[particle];
            let relief = match piece.kind {
                PieceKind::Sheet => packed_relief(described.relief_height, described.relief_depth),
                PieceKind::Strands => 0.0,
            };
            described.rest.extend(relief).to_array()
        })
        .collect();
    let body = &asset.body;
    let skins: Vec<([u32; 4], [f32; 4])> = body
        .vertices
        .iter()
        .map(|vertex| skinning(topology, &vertex.joints, &vertex.weights))
        .collect();
    let springs = springs(topology, asset, styles);
    let borders: Vec<u32> = topology
        .borders
        .owned
        .iter()
        .chain(&topology.body_borders.owned)
        .copied()
        .collect();
    let sections = Sections {
        rest: writer.section(&rest),
        anchors: writer.section(&anchors(topology, asset)),
        traits: writer.section(&traits(topology, asset, styles)),
        offsets: writer.section(&offsets(topology)),
        links: writer.section(&links(topology, &springs)),
        bends: writer.section(&bends(topology, asset, styles)),
        child_items: writer.section(&topology.child_items),
        tethers: writer.section(&tethers(topology, asset, styles)),
        plan: writer.section(&topology.plan),
        followers: writer.section(&topology.followers),
        triangles: writer.section(&topology.triangles),
        incident_starts: writer.section(&topology.incident_starts),
        incident: writer.section(&topology.incident),
        binds: writer.section(&binds(topology, asset)),
        strand_nodes: writer.section(&strand_nodes(topology, asset)),
        absorb_starts: writer.section(&topology.absorb_starts),
        absorb: writer.section(&topology.absorb),
        body_rest: writer.section(
            &body
                .vertices
                .iter()
                .map(|vertex| {
                    let limb = limb_code(strongest_limb(asset, vertex));
                    vertex.rest.extend(limb as f32).to_array()
                })
                .collect::<Vec<_>>(),
        ),
        body_joints: writer.section(&skins.iter().map(|skin| skin.0).collect::<Vec<_>>()),
        body_weights: writer.section(&skins.iter().map(|skin| skin.1).collect::<Vec<_>>()),
        body_triangles: writer.section(
            &body
                .surfaces()
                .enumerate()
                .map(|(index, corners)| {
                    let closed = u32::from(index < body.triangles.len());
                    let vertex = &body.vertices[corners[0] as usize];
                    let limb = strongest_limb(asset, vertex);
                    [
                        corners[0],
                        corners[1],
                        corners[2],
                        closed | limb_code(limb) << 1,
                    ]
                })
                .collect::<Vec<_>>(),
        ),
        edges: writer.section(&topology.borders.edges),
        body_edges: writer.section(&topology.body_borders.edges),
        borders: writer.section(&borders),
    };
    (writer.finish(), sections)
}

fn strongest_limb(asset: &ClothAsset, vertex: &BodyVertex) -> Option<Limb> {
    let strongest = (0..4)
        .max_by(|a, b| vertex.weights[*a].total_cmp(&vertex.weights[*b]))
        .map_or(vertex.joints[0], |at| vertex.joints[at]);
    asset.limbs.get(strongest.index()).copied().flatten()
}

fn packed_relief(above: f32, below: f32) -> f32 {
    let level =
        |relief: f32| ((relief.max(0.0) / RELIEF_STEP).round() as u32).min(RELIEF_LEVELS - 1);
    (level(above) * RELIEF_LEVELS + level(below)) as f32
}

fn spring(share: f32) -> f32 {
    let share = share.clamp(0.0, MOST_SHARE);
    FRAME_RATE * FRAME_RATE * share / (1.0 - share)
}

fn skinning(
    topology: &Topology,
    joints: &[rikka_model_core::NodeId; 4],
    weights: &[f32; 4],
) -> ([u32; 4], [f32; 4]) {
    let total: f32 = weights.iter().sum();
    let mut slots = [0u32; 4];
    let mut shares = [0.0f32; 4];
    for at in 0..4 {
        if weights[at] > 0.0 {
            slots[at] = topology.slot_of[&joints[at]];
            shares[at] = weights[at] / total;
        }
    }
    (slots, shares)
}

fn anchors(topology: &Topology, asset: &ClothAsset) -> Vec<AnchorRecord> {
    topology
        .order
        .iter()
        .enumerate()
        .map(|(index, &(piece, particle))| {
            let described = &asset.pieces[piece].particles[particle];
            match described.anchor {
                Anchor::Skinned { joints, weights } => {
                    let (ids, weights) = skinning(topology, &joints, &weights);
                    AnchorRecord {
                        ids,
                        weights,
                        extra: topology.rest_normals[index].extend(0.0).to_array(),
                        support: described.support.extend(0.0).to_array(),
                    }
                }
                Anchor::Surface {
                    triangle,
                    uv,
                    offset,
                } => AnchorRecord {
                    ids: [triangle, 0, 0, 0],
                    weights: [uv.x, uv.y, 0.0, 0.0],
                    extra: offset.extend(SURFACE).to_array(),
                    support: [0.0; 4],
                },
            }
        })
        .collect()
}

fn traits(topology: &Topology, asset: &ClothAsset, styles: &[Style]) -> Vec<TraitRecord> {
    let solids: Vec<BodyShape> = asset
        .body
        .colliders
        .iter()
        .map(|collider| collider.placed(&asset.rest_worlds))
        .collect();
    let mut guides = vec![0u32; topology.order.len()];
    for [side, origin, ..] in &topology.followers {
        guides[*side as usize] = *origin;
    }
    topology
        .order
        .iter()
        .enumerate()
        .map(|(index, &(piece, particle))| {
            let described_piece = &asset.pieces[piece];
            let described = &described_piece.particles[particle];
            let style = &styles[piece];
            let depth = described.depth.clamp(0.0, 1.0);
            let reach = style.reach_at(described.reach, described.spread, depth);
            let carry = style.inertia.depth_carried * (1.0 - depth * depth);
            let radius = described.radius.max(NEAREST_GAP);
            let thickness = match described_piece.kind {
                PieceKind::Strands => radius.min(style.thickness.max(NEAREST_GAP)),
                PieceKind::Sheet => style.thickness.max(NEAREST_GAP),
            };
            let follows = topology.chains[piece].follows(particle as u32);
            let solid_gap = solids
                .iter()
                .map(|solid| solid.distance(described.rest))
                .fold(-BACKSTOP_INSET, f32::min);
            TraitRecord {
                a: [
                    topology.inverse_mass[index],
                    style.damping.sample(depth).clamp(0.0, 1.0),
                    spring(style.pull.sample(depth)),
                    if reach.is_finite() && reach >= 0.0 {
                        reach
                    } else {
                        OFF
                    },
                ],
                b: [
                    topology.aero_areas[index],
                    style
                        .backstop_at(described_piece.kind, depth)
                        .unwrap_or(OFF),
                    thickness,
                    radius,
                ],
                c: [
                    carry.clamp(0.0, 1.0),
                    topology.root_distance[index],
                    0.0,
                    1.0 / described.mass,
                ],
                d: [
                    piece as u32,
                    topology.components[index],
                    described
                        .parent
                        .map_or(NONE, |parent| topology.gpu[piece][parent as usize]),
                    depth.to_bits(),
                ],
                e: [
                    spring(style.restore.sample(depth)),
                    solid_gap,
                    guides[index] as f32,
                    described.clearance.clamp(0.0, radius),
                ],
                f: [
                    style.friction.clamp(0.0, 1.0),
                    style.viscosity.clamp(0.0, 1.0),
                    SOFTEST_COMPRESSION
                        * 10.0f32.powf(COMPRESSION_DECADES * style.compression.clamp(0.0, 1.0)),
                    f32::from(
                        u8::from(described.clearance < 0.0) * UNDER
                            + u8::from(follows) * FOLLOWER
                            + u8::from(described.pinned) * SEAM,
                    ),
                ],
            }
        })
        .collect()
}

struct Spring {
    ends: [u32; 2],
    yields: bool,
    rest: f32,
    reduced_mass: f32,
    compliance: f32,
}

fn offsets(topology: &Topology) -> Vec<[u32; 4]> {
    (0..topology.edge_starts.len())
        .map(|at| {
            [
                topology.edge_starts[at],
                topology.bend_starts[at],
                topology.child_starts[at],
                topology.tether_starts[at],
            ]
        })
        .collect()
}

fn links(topology: &Topology, springs: &[Spring]) -> Vec<LinkRecord> {
    topology
        .edge_items
        .iter()
        .zip(&topology.edge_owners)
        .map(|(&item, &owner)| {
            let spring = &springs[item as usize];
            let end = usize::from(spring.ends[0] != owner);
            LinkRecord {
                other: spring.ends[1 - end] | if spring.yields { LINK_YIELDS } else { 0 },
                rest: spring.rest,
                reduced_mass: spring.reduced_mass,
                compliance: spring.compliance,
            }
        })
        .collect()
}

fn springs(topology: &Topology, asset: &ClothAsset, styles: &[Style]) -> Vec<Spring> {
    topology
        .edges
        .iter()
        .map(|&(piece, index)| {
            let edge = asset.pieces[piece].edges[index];
            let style = &styles[piece];
            let share = match edge.kind {
                EdgeKind::Structural => 1.0,
                EdgeKind::Shear => SHEAR_SHARE,
                EdgeKind::Lateral => LATERAL_SHARE,
            };
            let ends = edge.ends.map(|end| topology.gpu[piece][end as usize]);
            let inverse: f32 = ends
                .iter()
                .map(|&id| topology.inverse_mass[id as usize])
                .sum();
            let reduced_mass = 1.0 / inverse.max(f32::MIN_POSITIVE);
            let hardness = (style.stretch * share).clamp(0.0, 1.0);
            let stiffness =
                STRETCH_STIFFNESS * reduced_mass * 10.0f32.powf(STRETCH_DECADES * (hardness - 1.0));
            Spring {
                ends,
                yields: edge.kind == EdgeKind::Lateral,
                rest: edge.rest,
                reduced_mass,
                compliance: 1.0 / stiffness,
            }
        })
        .collect()
}

fn bends(topology: &Topology, asset: &ClothAsset, styles: &[Style]) -> Vec<BendRecord> {
    topology
        .bends
        .iter()
        .zip(&topology.bend_slots)
        .map(|(&(piece, index), &slots)| {
            let described_piece = &asset.pieces[piece];
            let style = &styles[piece];
            let corners = topology.chains[piece].kinks[index];
            let count = corners.iter().filter(|&&corner| corner != ABSENT).count();
            let ids = corners.map(|particle| match particle {
                ABSENT => NONE,
                particle => topology.gpu[piece][particle as usize],
            });
            let rest = corners.map(|particle| match particle {
                ABSENT => Vec3::ZERO,
                particle => described_piece.particles[particle as usize].rest,
            });
            let centre = rest.iter().sum::<Vec3>() / count as f32;
            let lightest = ids
                .iter()
                .filter(|&&id| id != NONE)
                .map(|&id| topology.inverse_mass[id as usize])
                .filter(|inverse| *inverse > 0.0)
                .map(|inverse| 1.0 / inverse)
                .fold(f32::MAX, f32::min);
            let bend_share = style.bend.clamp(0.0, 1.0);
            let stiffness = match described_piece.kind {
                PieceKind::Sheet => {
                    let [p0, p1, p2, p3] = rest;
                    let hinge = (p1 - p0).length();
                    let areas = 0.5
                        * ((p1 - p0).cross(p2 - p0).length() + (p1 - p0).cross(p3 - p0).length());
                    let height = (areas / hinge.max(f32::MIN_POSITIVE)).max(THINNEST_HINGE);
                    let rigidity = SOFTEST_RIGIDITY * 10.0f32.powf(RIGIDITY_DECADES * bend_share);
                    6.0 * rigidity * hinge / (height.powi(3) * topology.mean_mass[piece])
                }
                PieceKind::Strands => {
                    lightest * SOFTEST_STRAND_BEND * 10.0f32.powf(STRAND_BEND_DECADES * bend_share)
                }
            };
            let stiffness = stiffness.min(STIFFEST_BEND * lightest);
            let viscosity = style.viscosity.clamp(0.0, 1.0);
            BendRecord {
                ids,
                slots,
                rest: rest.map(|corner| (corner - centre).extend(stiffness).to_array()),
                damping: ids.map(|id| match id {
                    NONE => 0.0,
                    id => match topology.inverse_mass[id as usize] {
                        0.0 => 0.0,
                        inverse => 2.0 * viscosity * (stiffness / inverse).sqrt(),
                    },
                }),
            }
        })
        .collect()
}

fn tethers(topology: &Topology, asset: &ClothAsset, styles: &[Style]) -> Vec<TetherRecord> {
    topology
        .tethers
        .iter()
        .map(|&(piece, index)| {
            let tether = asset.pieces[piece].tethers[index];
            let scale = styles[piece].tether;
            TetherRecord {
                anchor: topology.gpu[piece][tether.anchor as usize],
                length: if scale > 0.0 {
                    tether.length * scale * (1.0 + TETHER_SLACK)
                } else {
                    f32::MAX
                },
                padding: [0; 2],
            }
        })
        .collect()
}

fn binds(topology: &Topology, asset: &ClothAsset) -> Vec<BindRecord> {
    let strand_node_bases = strand_node_bases(asset);
    let resting: Vec<Resting<'_>> = asset.pieces.iter().map(Resting::new).collect();
    topology
        .binds
        .iter()
        .map(|&(piece, index)| {
            let bind = asset.pieces[piece].bindings[index];
            let slot = topology.nodes.binary_search(&bind.node).unwrap_or(0) as u32;
            let (kind, target) = match bind.target {
                BindTarget::Triangles(influences) => (
                    0,
                    on_triangles(topology, piece, &influences, &resting[piece]),
                ),
                BindTarget::Strand(strand) => {
                    (STRAND, on_strand(strand_node_bases[piece], &strand))
                }
            };
            BindRecord {
                header: [
                    slot | kind,
                    bind.vertex,
                    bind.blend.clamp(0.0, 1.0).to_bits(),
                    bind.gap.to_bits(),
                ],
                target,
            }
        })
        .collect()
}

struct Resting<'a> {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    piece: &'a Piece,
}

impl<'a> Resting<'a> {
    fn new(piece: &'a Piece) -> Resting<'a> {
        let positions = piece.rest_positions();
        Resting {
            normals: particle_normals(&positions, &piece.triangles),
            positions,
            piece,
        }
    }

    fn rise(&self, influence: &Influence) -> f32 {
        let corners = self.piece.triangles[influence.triangle as usize];
        Frame::from_triangle(
            corners.map(|corner| self.positions[corner as usize]),
            corners.map(|corner| self.normals[corner as usize]),
            influence.uv,
        )
        .normal
        .y
    }
}

fn on_triangles(
    topology: &Topology,
    piece: usize,
    influences: &[Influence],
    resting: &Resting<'_>,
) -> [[u32; 4]; 10] {
    let total: f32 = influences.iter().map(|influence| influence.weight).sum();
    let mut records = [InfluenceRecord::default(); 3];
    for (slot, influence) in records.iter_mut().zip(influences) {
        if influence.weight == 0.0 {
            continue;
        }
        let [nx, ny] = octahedral(influence.normal);
        let [tx, ty] = octahedral(influence.tangent);
        *slot = InfluenceRecord {
            triangle: topology.triangle_base[piece] + influence.triangle,
            place: [influence.uv.x, influence.uv.y, influence.weight / total],
            offset: influence.offset.extend(resting.rise(influence)).to_array(),
            directions: [nx, ny, tx, ty],
        };
    }
    let mut target = [[0u32; 4]; 10];
    let words: &[[u32; 4]] = bytemuck::cast_slice(&records);
    target[..words.len()].copy_from_slice(words);
    target
}

fn on_strand(base: u32, strand: &StrandBinding) -> [[u32; 4]; 10] {
    let total: f32 = strand.weights.iter().map(|entry| entry.weight).sum();
    let mut record = StrandRecord::default();
    let weights = strand.weights.iter().filter(|entry| entry.weight > 0.0);
    for ((strand_node, weight), entry) in record
        .strand_nodes
        .iter_mut()
        .zip(record.weights.iter_mut())
        .zip(weights)
    {
        *strand_node = base + entry.strand_node;
        *weight = entry.weight / total;
    }
    let [nx, ny] = octahedral(strand.normal);
    let [tx, ty] = octahedral(strand.tangent);
    record.offset = strand.offset.extend(0.0).to_array();
    record.directions = [nx, ny, tx, ty];
    bytemuck::cast(record)
}

fn strand_node_bases(asset: &ClothAsset) -> Vec<u32> {
    asset
        .pieces
        .iter()
        .scan(0u32, |base, piece| {
            let start = *base;
            *base += piece.strand_nodes.len() as u32;
            Some(start)
        })
        .collect()
}

fn strand_nodes(topology: &Topology, asset: &ClothAsset) -> Vec<StrandNodeRecord> {
    asset
        .pieces
        .iter()
        .enumerate()
        .flat_map(|(piece, described_piece)| {
            let rest = described_piece.rest_positions();
            let gpu = &topology.gpu[piece];
            described_piece.strand_nodes.iter().map(move |strand_node| {
                let frame = strand_node.frame(&rest);
                let [from, to] = strand_node.along.map(|end| gpu[end as usize]);
                StrandNodeRecord {
                    ids: [
                        gpu[strand_node.origin as usize],
                        gpu[strand_node.side as usize],
                        from,
                        to,
                    ],
                    tangent: frame.tangent.extend(0.0).to_array(),
                    bitangent: frame.bitangent.extend(0.0).to_array(),
                }
            })
        })
        .collect()
}
