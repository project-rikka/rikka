use rikka_physics_tailor::{Piece, PieceKind};

pub(crate) const ABSENT: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Follower {
    pub(crate) side: u32,
    pub(crate) origin: u32,
    pub(crate) along: [u32; 2],
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Chain {
    follows: Vec<bool>,
    parents: Vec<Option<u32>>,
    carried: Vec<f32>,
    pub(crate) kinks: Vec<[u32; 4]>,
    pub(crate) followers: Vec<Follower>,
}

impl Chain {
    pub(crate) fn of(piece: &Piece) -> Chain {
        let count = piece.particles.len();
        let mut chain = Chain {
            follows: vec![false; count],
            parents: piece
                .particles
                .iter()
                .map(|particle| particle.parent)
                .collect(),
            carried: vec![0.0; count],
            kinks: Vec::new(),
            followers: Vec::new(),
        };
        if piece.kind != PieceKind::Strands {
            chain.kinks = piece
                .bends
                .iter()
                .map(|bend| [bend.hinge[0], bend.hinge[1], bend.wings[0], bend.wings[1]])
                .collect();
            return chain;
        }
        let mut node_of = vec![ABSENT; count];
        for (index, node) in piece.strand_nodes.iter().enumerate() {
            node_of[node.origin as usize] = index as u32;
        }
        for node in &piece.strand_nodes {
            let (origin, side) = (node.origin as usize, node.side as usize);
            let parent = node.along[0];
            chain.parents[origin] = (parent != node.origin).then_some(parent);
            chain.parents[side] = None;
            if piece.particles[side].pinned {
                continue;
            }
            chain.follows[side] = true;
            chain.carried[origin] += piece.particles[side].mass;
            chain.followers.push(Follower {
                side: node.side,
                origin: node.origin,
                along: node.along,
            });
            let before = match node_of[parent as usize] {
                ABSENT => parent,
                at => piece.strand_nodes[at as usize].along[0],
            };
            if parent != node.origin && before != parent {
                chain.kinks.push([before, parent, node.origin, ABSENT]);
            }
        }
        chain
    }

    pub(crate) fn follows(&self, particle: u32) -> bool {
        self.follows[particle as usize]
    }

    pub(crate) fn parent(&self, particle: usize) -> Option<u32> {
        self.parents[particle]
    }

    pub(crate) fn mass(&self, piece: &Piece, particle: usize) -> f32 {
        piece.particles[particle].mass + self.carried[particle]
    }

    pub(crate) fn movable(&self, piece: &Piece, particle: u32) -> bool {
        let sewn = piece.kind == PieceKind::Sheet;
        (sewn || !piece.particles[particle as usize].pinned) && !self.follows(particle)
    }
}
