use std::collections::BTreeMap;

use glam::Vec3;
use rikka_model_core::NodeId;
use rikka_physics_tailor::{Anchor, BindTarget, ClothAsset, Piece, PieceKind};

use crate::layout::borders::Borders;
use crate::layout::chain::{ABSENT, Chain};
use crate::layout::colouring::colour;
use crate::layout::records::NONE;

pub(crate) const BEND_CORNERS: u32 = 4;
const COLOUR_CHUNK: u32 = 256;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Span {
    pub(crate) first: u32,
    pub(crate) count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Group {
    pub(crate) particles: Span,
    pub(crate) triangles: Span,
    pub(crate) plan: u32,
    pub(crate) colours: u32,
    pub(crate) bends: Span,
    pub(crate) followers: Span,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Frame {
    pub(crate) slot: u32,
    pub(crate) centre: Vec3,
}

#[derive(Clone, Debug)]
pub(crate) struct Topology {
    pub(crate) order: Vec<(usize, usize)>,
    pub(crate) gpu: Vec<Vec<u32>>,
    pub(crate) chains: Vec<Chain>,
    pub(crate) followers: Vec<[u32; 4]>,
    pub(crate) groups: Vec<Group>,
    pub(crate) triangles: Vec<[u32; 4]>,
    pub(crate) triangle_base: Vec<u32>,
    pub(crate) incident_starts: Vec<u32>,
    pub(crate) incident: Vec<u32>,
    pub(crate) edges: Vec<(usize, usize)>,
    pub(crate) edge_starts: Vec<u32>,
    pub(crate) edge_items: Vec<u32>,
    pub(crate) edge_owners: Vec<u32>,
    pub(crate) bends: Vec<(usize, usize)>,
    pub(crate) bend_starts: Vec<u32>,
    pub(crate) bend_slots: Vec<[u32; 4]>,
    pub(crate) child_starts: Vec<u32>,
    pub(crate) child_items: Vec<u32>,
    pub(crate) tether_starts: Vec<u32>,
    pub(crate) tethers: Vec<(usize, usize)>,
    pub(crate) plan: Vec<u32>,
    pub(crate) components: Vec<u32>,
    pub(crate) root_distance: Vec<f32>,
    pub(crate) rest_normals: Vec<Vec3>,
    pub(crate) aero_areas: Vec<f32>,
    pub(crate) inverse_mass: Vec<f32>,
    pub(crate) mean_mass: Vec<f32>,
    pub(crate) slots: Vec<NodeId>,
    pub(crate) slot_of: BTreeMap<NodeId, u32>,
    pub(crate) reach: Vec<f32>,
    pub(crate) frames: Vec<Frame>,
    pub(crate) nodes: Vec<NodeId>,
    pub(crate) binds: Vec<(usize, usize)>,
    pub(crate) absorb_starts: Vec<u32>,
    pub(crate) absorb: Vec<[u32; 4]>,
    pub(crate) layer_triangles: Vec<[u32; 4]>,
    pub(crate) sheets: Vec<bool>,
    pub(crate) borders: Borders,
    pub(crate) body_borders: Borders,
    pub(crate) surface_edges: usize,
    pub(crate) carrier: usize,
    pub(crate) extent: f32,
}

impl Topology {
    pub(crate) fn build(asset: &ClothAsset) -> Topology {
        let slot_of = slots(asset);
        let slots: Vec<NodeId> = slot_of.keys().copied().collect();
        let mut layers: Vec<u8> = asset.pieces.iter().map(|piece| piece.layer).collect();
        layers.sort_unstable();
        layers.dedup();
        let mut topology = Topology {
            order: Vec::new(),
            gpu: asset
                .pieces
                .iter()
                .map(|piece| vec![NONE; piece.particles.len()])
                .collect(),
            chains: asset.pieces.iter().map(Chain::of).collect(),
            followers: Vec::new(),
            groups: Vec::new(),
            triangles: Vec::new(),
            triangle_base: vec![0; asset.pieces.len()],
            incident_starts: Vec::new(),
            incident: Vec::new(),
            edges: Vec::new(),
            edge_starts: Vec::new(),
            edge_items: Vec::new(),
            edge_owners: Vec::new(),
            bends: Vec::new(),
            bend_starts: Vec::new(),
            bend_slots: Vec::new(),
            child_starts: Vec::new(),
            child_items: Vec::new(),
            tether_starts: Vec::new(),
            tethers: Vec::new(),
            plan: Vec::new(),
            components: Vec::new(),
            root_distance: Vec::new(),
            rest_normals: Vec::new(),
            aero_areas: Vec::new(),
            inverse_mass: Vec::new(),
            mean_mass: asset
                .pieces
                .iter()
                .map(|piece| {
                    let total: f32 = piece.particles.iter().map(|particle| particle.mass).sum();
                    total / piece.particles.len().max(1) as f32
                })
                .collect(),
            reach: reach(asset, &slot_of),
            frames: asset
                .pieces
                .iter()
                .map(|piece| frame(piece, asset, &slot_of))
                .collect(),
            nodes: Vec::new(),
            binds: Vec::new(),
            absorb_starts: Vec::new(),
            absorb: Vec::new(),
            layer_triangles: Vec::new(),
            sheets: asset
                .pieces
                .iter()
                .map(|piece| piece.kind == PieceKind::Sheet)
                .collect(),
            borders: Borders::default(),
            body_borders: Borders::of(asset.body.surfaces().map(Some)),
            surface_edges: 0,
            carrier: carrier(asset),
            extent: 0.0,
            slots,
            slot_of,
        };
        let longest = asset
            .pieces
            .iter()
            .map(|piece| piece.particles.len())
            .max()
            .unwrap_or(0);
        let mut ranges: BTreeMap<u8, [u32; 4]> = BTreeMap::new();
        for layer in layers {
            let first = topology.triangles.len() as u32;
            for pack in packs(asset, layer, longest) {
                topology.add_group(asset, &pack);
            }
            ranges.insert(layer, [first, topology.triangles.len() as u32, 0, 0]);
        }
        topology.layer_triangles = asset
            .pieces
            .iter()
            .map(|piece| {
                let [first, end, ..] = ranges[&piece.layer];
                let outside = piece
                    .outside
                    .iter()
                    .fold(0, |limbs, limb| limbs | 1 << *limb as u32);
                [first, end, outside, 0]
            })
            .collect();
        topology.finish(asset);
        topology
    }

    pub(crate) fn count(&self) -> u32 {
        self.order.len() as u32
    }

    fn add_group(&mut self, asset: &ClothAsset, pieces: &[usize]) {
        let first = self.order.len() as u32;
        let members: Vec<(usize, usize)> = pieces
            .iter()
            .flat_map(|&piece| (0..asset.pieces[piece].particles.len()).map(move |at| (piece, at)))
            .collect();
        let local: BTreeMap<(usize, usize), usize> = members
            .iter()
            .enumerate()
            .map(|(at, member)| (*member, at))
            .collect();
        let chains = &self.chains;
        let movable =
            |piece: usize, particle: u32| chains[piece].movable(&asset.pieces[piece], particle);
        let mut touching: Vec<Vec<u32>> = vec![Vec::new(); members.len()];
        let mut elements = 0u32;
        let mut touch = |piece: usize, ids: &[u32]| {
            for &id in ids {
                touching[local[&(piece, id as usize)]].push(elements);
            }
            elements += 1;
        };
        let mut edges = Vec::new();
        let mut bends = Vec::new();
        for &piece in pieces {
            let described = &asset.pieces[piece];
            for (index, edge) in described.edges.iter().enumerate() {
                if edge.ends.iter().any(|&end| movable(piece, end))
                    && !edge.ends.iter().any(|&end| chains[piece].follows(end))
                {
                    edges.push((piece, index));
                    touch(piece, &edge.ends);
                }
            }
            for (index, kink) in chains[piece].kinks.iter().enumerate() {
                if kink.iter().any(|&id| id != ABSENT && movable(piece, id)) {
                    bends.push((piece, index));
                }
            }
            for child in 0..described.particles.len() {
                if let Some(parent) = chains[piece].parent(child) {
                    touch(piece, &[child as u32, parent]);
                }
            }
        }
        let free: Vec<usize> = (0..members.len())
            .filter(|&at| movable(members[at].0, members[at].1 as u32))
            .collect();
        let lists: Vec<Vec<u32>> = free.iter().map(|&at| touching[at].clone()).collect();
        let colours = colour(&lists, elements as usize);
        let count = colours.iter().map(|&colour| colour + 1).max().unwrap_or(0);
        let mut ranked: Vec<(u32, usize)> = vec![(u32::MAX, 0); members.len()];
        for (at, rank) in ranked.iter_mut().enumerate() {
            rank.1 = at;
        }
        for (&at, &colour) in free.iter().zip(&colours) {
            ranked[at].0 = colour;
        }
        ranked.sort_unstable();
        let plan = self.plan.len() as u32;
        for colour in 0..count {
            let from = ranked.partition_point(|(rank, _)| *rank < colour) as u32;
            let to = ranked.partition_point(|(rank, _)| *rank <= colour) as u32;
            for chunk in (from..to).step_by(COLOUR_CHUNK as usize) {
                let end = (chunk + COLOUR_CHUNK).min(to);
                self.plan.extend_from_slice(&[first + chunk, first + end]);
            }
        }
        let count = (self.plan.len() as u32 - plan) / 2;
        for (at, &(_, member)) in ranked.iter().enumerate() {
            let (piece, particle) = members[member];
            self.gpu[piece][particle] = first + at as u32;
            self.order.push((piece, particle));
        }
        let triangles = self.triangles.len() as u32;
        for &piece in pieces {
            self.triangle_base[piece] = self.triangles.len() as u32;
            let map = &self.gpu[piece];
            self.triangles
                .extend(asset.pieces[piece].triangles.iter().map(|corners| {
                    [
                        map[corners[0] as usize],
                        map[corners[1] as usize],
                        map[corners[2] as usize],
                        piece as u32,
                    ]
                }));
        }
        let span = |from: usize, to: usize| Span {
            first: from as u32,
            count: (to - from) as u32,
        };
        let bend_base = self.bends.len();
        self.edges.extend(edges);
        self.bends.extend(bends);
        let follower_base = self.followers.len();
        for &piece in pieces {
            let map = &self.gpu[piece];
            self.followers
                .extend(self.chains[piece].followers.iter().map(|follower| {
                    [
                        map[follower.side as usize],
                        map[follower.origin as usize],
                        map[follower.along[0] as usize],
                        map[follower.along[1] as usize],
                    ]
                }));
        }
        self.groups.push(Group {
            particles: span(first as usize, self.order.len()),
            triangles: span(triangles as usize, self.triangles.len()),
            plan,
            colours: count,
            bends: span(bend_base, self.bends.len()),
            followers: span(follower_base, self.followers.len()),
        });
    }

    fn finish(&mut self, asset: &ClothAsset) {
        let count = self.order.len();
        let mut incident: Vec<Vec<u32>> = vec![Vec::new(); count];
        for (index, corners) in self.triangles.iter().enumerate() {
            for &corner in &corners[..3] {
                incident[corner as usize].push(index as u32);
            }
        }
        self.incident_starts = csr(&incident, &mut self.incident);
        let mut edges: Vec<Vec<u32>> = vec![Vec::new(); count];
        for (item, &(piece, index)) in self.edges.iter().enumerate() {
            for end in asset.pieces[piece].edges[index].ends {
                edges[self.gpu[piece][end as usize] as usize].push(item as u32);
            }
        }
        self.edge_starts = csr(&edges, &mut self.edge_items);
        self.edge_owners = edges
            .iter()
            .enumerate()
            .flat_map(|(particle, list)| std::iter::repeat_n(particle as u32, list.len()))
            .collect();
        let mut bends: Vec<Vec<u32>> = vec![Vec::new(); count];
        for (item, &(piece, index)) in self.bends.iter().enumerate() {
            for (corner, id) in self.chains[piece].kinks[index].into_iter().enumerate() {
                if id != ABSENT {
                    bends[self.gpu[piece][id as usize] as usize]
                        .push(item as u32 * BEND_CORNERS + corner as u32);
                }
            }
        }
        let mut bend_items = Vec::new();
        self.bend_starts = csr(&bends, &mut bend_items);
        self.bend_slots = vec![[NONE; 4]; self.bends.len()];
        for (slot, item) in bend_items.into_iter().enumerate() {
            self.bend_slots[(item / BEND_CORNERS) as usize][(item % BEND_CORNERS) as usize] =
                slot as u32;
        }
        let mut children: Vec<Vec<u32>> = vec![Vec::new(); count];
        let mut tethers: Vec<Vec<(usize, usize)>> = vec![Vec::new(); count];
        for (piece, described_piece) in asset.pieces.iter().enumerate() {
            for child in 0..described_piece.particles.len() {
                if let Some(parent) = self.chains[piece].parent(child) {
                    children[self.gpu[piece][parent as usize] as usize]
                        .push(self.gpu[piece][child]);
                }
            }
            for (index, tether) in described_piece.tethers.iter().enumerate() {
                if !self.chains[piece].follows(tether.particle) {
                    tethers[self.gpu[piece][tether.particle as usize] as usize]
                        .push((piece, index));
                }
            }
        }
        self.child_starts = csr(&children, &mut self.child_items);
        self.tether_starts = vec![0];
        for list in tethers {
            self.tethers.extend(list);
            self.tether_starts.push(self.tethers.len() as u32);
        }
        let normals: Vec<Vec<Vec3>> = asset.pieces.iter().map(rest_normals).collect();
        let areas: Vec<Vec<f32>> = asset
            .pieces
            .iter()
            .zip(&self.chains)
            .map(|(piece, chain)| {
                let mut areas = aero_areas(piece);
                for follower in &chain.followers {
                    areas[follower.origin as usize] += areas[follower.side as usize];
                }
                areas
            })
            .collect();
        for &(piece, particle) in &self.order {
            let described_piece = &asset.pieces[piece];
            let chain = &self.chains[piece];
            self.root_distance
                .push(root_distance(described_piece, chain, particle));
            self.rest_normals.push(normals[piece][particle]);
            self.aero_areas.push(areas[piece][particle]);
            self.inverse_mass
                .push(if chain.movable(described_piece, particle as u32) {
                    self.mean_mass[piece] / chain.mass(described_piece, particle)
                } else {
                    0.0
                });
        }
        for (piece, described_piece) in asset.pieces.iter().enumerate() {
            self.binds
                .extend((0..described_piece.bindings.len()).map(|bind| (piece, bind)));
            self.nodes
                .extend(described_piece.bindings.iter().map(|bind| bind.node));
        }
        self.nodes.sort_unstable();
        self.nodes.dedup();
        self.components = vec![0; count];
        let mut next = 0u32;
        for (piece, described_piece) in asset.pieces.iter().enumerate() {
            let labels = sheets(described_piece);
            let mut renamed = BTreeMap::new();
            for (particle, label) in labels.iter().enumerate() {
                let id = *renamed.entry(*label).or_insert_with(|| {
                    next += 1;
                    next - 1
                });
                self.components[self.gpu[piece][particle] as usize] = id;
            }
        }
        self.absorbing(asset);
        self.bordering(asset);
    }

    fn bordering(&mut self, asset: &ClothAsset) {
        self.borders = Borders::of(self.triangles.iter().map(|&[a, b, c, piece]| {
            (asset.pieces[piece as usize].kind == PieceKind::Sheet).then_some([a, b, c])
        }));
        self.surface_edges = self.borders.edges.len();
        for ((piece, chain), map) in asset.pieces.iter().zip(&self.chains).zip(&self.gpu) {
            if piece.kind != PieceKind::Strands {
                continue;
            }
            let guides = (0..piece.particles.len())
                .filter(|&child| !chain.follows(child as u32))
                .filter_map(|child| Some([child as u32, chain.parent(child)?]));
            self.borders
                .edges
                .extend(guides.map(|ends| ends.map(|end| map[end as usize])));
        }
        let centre = self.frames[self.carrier].centre;
        self.extent = asset
            .pieces
            .iter()
            .flat_map(|piece| piece.particles.iter().map(|particle| particle.rest))
            .chain(asset.body.vertices.iter().map(|vertex| vertex.rest))
            .map(|rest| rest.distance(centre))
            .fold(0.0, f32::max);
    }

    fn absorbing(&mut self, asset: &ClothAsset) {
        let mut lists: Vec<Vec<[u32; 4]>> = vec![Vec::new(); self.order.len()];
        for &(piece, index) in &self.binds {
            let described_piece = &asset.pieces[piece];
            let bind = described_piece.bindings[index];
            let node = self.nodes.binary_search(&bind.node).unwrap_or(0) as u32;
            for (particle, weight) in shares(described_piece, &bind.target) {
                if weight > 0.0 {
                    let particle = self.gpu[piece][particle as usize] as usize;
                    lists[particle].push([node, bind.vertex, weight.to_bits(), 0]);
                }
            }
        }
        self.absorb_starts = vec![0];
        for list in lists {
            self.absorb.extend(list);
            self.absorb_starts.push(self.absorb.len() as u32);
        }
    }
}

fn carrier(asset: &ClothAsset) -> usize {
    asset
        .pieces
        .iter()
        .enumerate()
        .max_by_key(|(at, piece)| {
            (
                piece.kind == PieceKind::Sheet,
                piece.particles.len(),
                std::cmp::Reverse(*at),
            )
        })
        .map_or(0, |(at, _)| at)
}

fn shares(piece: &Piece, hold: &BindTarget) -> Vec<(u32, f32)> {
    match hold {
        BindTarget::Triangles(influences) => {
            let total: f32 = influences.iter().map(|influence| influence.weight).sum();
            influences
                .iter()
                .filter(|influence| influence.weight > 0.0)
                .flat_map(|influence| {
                    let corners = piece.triangles[influence.triangle as usize];
                    let shares = [
                        1.0 - influence.uv.x - influence.uv.y,
                        influence.uv.x,
                        influence.uv.y,
                    ];
                    corners
                        .into_iter()
                        .zip(shares.map(|share| influence.weight / total * share))
                })
                .collect()
        }
        BindTarget::Strand(strand) => {
            let total: f32 = strand.weights.iter().map(|entry| entry.weight).sum();
            strand
                .weights
                .iter()
                .filter(|entry| entry.weight > 0.0)
                .flat_map(|entry| {
                    let strand_node = piece.strand_nodes[entry.strand_node as usize];
                    let half = entry.weight / total * 0.5;
                    [(strand_node.origin, half), (strand_node.side, half)]
                })
                .collect()
        }
    }
}

fn sheets(piece: &Piece) -> Vec<usize> {
    let mut labels: Vec<usize> = (0..piece.particles.len()).collect();
    fn root(labels: &mut [usize], mut at: usize) -> usize {
        while labels[at] != at {
            labels[at] = labels[labels[at]];
            at = labels[at];
        }
        at
    }
    for edge in &piece.edges {
        let a = root(&mut labels, edge.ends[0] as usize);
        let b = root(&mut labels, edge.ends[1] as usize);
        labels[a.max(b)] = a.min(b);
    }
    (0..labels.len()).map(|at| root(&mut labels, at)).collect()
}

fn csr(lists: &[Vec<u32>], flat: &mut Vec<u32>) -> Vec<u32> {
    let mut starts = Vec::with_capacity(lists.len() + 1);
    starts.push(0);
    for list in lists {
        flat.extend_from_slice(list);
        starts.push(flat.len() as u32);
    }
    starts
}

fn packs(asset: &ClothAsset, layer: u8, longest: usize) -> Vec<Vec<usize>> {
    let mut pieces: Vec<usize> = (0..asset.pieces.len())
        .filter(|&index| asset.pieces[index].layer == layer)
        .collect();
    pieces.sort_by_key(|&index| {
        (
            std::cmp::Reverse(asset.pieces[index].particles.len()),
            index,
        )
    });
    let mut packs: Vec<(usize, Vec<usize>)> = Vec::new();
    for piece in pieces {
        let count = asset.pieces[piece].particles.len();
        match packs
            .iter_mut()
            .find(|(filled, _)| filled + count <= longest)
        {
            Some((filled, members)) => {
                *filled += count;
                members.push(piece);
            }
            None => packs.push((count, vec![piece])),
        }
    }
    let mut packs: Vec<Vec<usize>> = packs
        .into_iter()
        .map(|(_, mut members)| {
            members.sort_unstable();
            members
        })
        .collect();
    packs.sort_unstable();
    packs
}

fn root_distance(piece: &Piece, chain: &Chain, particle: usize) -> f32 {
    let mut distance = 0.0;
    let mut at = particle;
    while let Some(parent) = chain.parent(at) {
        distance += piece.particles[at]
            .rest
            .distance(piece.particles[parent as usize].rest);
        at = parent as usize;
    }
    distance
}

fn aero_areas(piece: &Piece) -> Vec<f32> {
    let mut areas = vec![0.0; piece.particles.len()];
    for corners in &piece.triangles {
        let [a, b, c] = corners.map(|corner| piece.particles[corner as usize].rest);
        let doubled = (b - a).cross(c - a).length();
        for &corner in corners {
            areas[corner as usize] += doubled / 3.0;
        }
    }
    areas
}

fn rest_normals(piece: &Piece) -> Vec<Vec3> {
    let mut sums = vec![Vec3::ZERO; piece.particles.len()];
    for corners in &piece.triangles {
        let [a, b, c] = corners.map(|corner| piece.particles[corner as usize].rest);
        let face = (b - a).cross(c - a);
        for &corner in corners {
            sums[corner as usize] += face;
        }
    }
    sums.into_iter().map(Vec3::normalize_or_zero).collect()
}

fn slots(asset: &ClothAsset) -> BTreeMap<NodeId, u32> {
    let mut nodes = Vec::new();
    for piece in &asset.pieces {
        for particle in &piece.particles {
            if let Anchor::Skinned { joints, weights } = particle.anchor {
                nodes.extend(used(&joints, &weights));
            }
        }
    }
    for vertex in &asset.body.vertices {
        nodes.extend(used(&vertex.joints, &vertex.weights));
    }
    nodes.extend(asset.body.colliders.iter().map(|collider| collider.node));
    nodes.sort_unstable();
    nodes.dedup();
    nodes
        .into_iter()
        .enumerate()
        .map(|(slot, node)| (node, slot as u32))
        .collect()
}

fn used<'a>(joints: &'a [NodeId; 4], weights: &'a [f32; 4]) -> impl Iterator<Item = NodeId> + 'a {
    joints
        .iter()
        .zip(weights)
        .filter(|(_, weight)| **weight > 0.0)
        .map(|(joint, _)| *joint)
}

fn leaning(anchor: Anchor, asset: &ClothAsset) -> Vec<(NodeId, f32)> {
    match anchor {
        Anchor::Skinned { joints, weights } => joints.into_iter().zip(weights).collect(),
        Anchor::Surface { triangle, uv, .. } => {
            let corners = asset.body.triangles[triangle as usize];
            let shares = [1.0 - uv.x - uv.y, uv.x, uv.y];
            corners
                .iter()
                .zip(shares)
                .flat_map(|(&corner, share)| {
                    let vertex = &asset.body.vertices[corner as usize];
                    vertex
                        .joints
                        .into_iter()
                        .zip(vertex.weights.map(|weight| weight * share))
                })
                .collect()
        }
    }
}

fn frame(piece: &Piece, asset: &ClothAsset, slot_of: &BTreeMap<NodeId, u32>) -> Frame {
    let pinned: Vec<_> = piece
        .particles
        .iter()
        .filter(|particle| particle.pinned)
        .collect();
    let chosen = if pinned.is_empty() {
        piece.particles.iter().collect()
    } else {
        pinned
    };
    let mut totals: BTreeMap<u32, f32> = BTreeMap::new();
    for particle in &chosen {
        for (node, weight) in leaning(particle.anchor, asset) {
            if weight > 0.0 {
                *totals.entry(slot_of[&node]).or_default() += weight;
            }
        }
    }
    let slot = totals
        .iter()
        .fold((0, f32::NEG_INFINITY), |best, (&slot, &total)| {
            if total > best.1 { (slot, total) } else { best }
        })
        .0;
    let centre = chosen.iter().map(|particle| particle.rest).sum::<Vec3>() / chosen.len() as f32;
    Frame { slot, centre }
}

fn reach(asset: &ClothAsset, slot_of: &BTreeMap<NodeId, u32>) -> Vec<f32> {
    let mut reach = vec![0.0f32; slot_of.len()];
    let mut stretch = |node: NodeId, point: Vec3| {
        let origin = asset.rest_worlds[node.index()].w_axis.truncate();
        let slot = slot_of[&node] as usize;
        reach[slot] = reach[slot].max(point.distance(origin));
    };
    for piece in &asset.pieces {
        for particle in &piece.particles {
            if let Anchor::Skinned { joints, weights } = particle.anchor {
                for node in used(&joints, &weights) {
                    stretch(node, particle.rest);
                }
            }
        }
    }
    for vertex in &asset.body.vertices {
        for node in used(&vertex.joints, &vertex.weights) {
            stretch(node, vertex.rest);
        }
    }
    reach
}
