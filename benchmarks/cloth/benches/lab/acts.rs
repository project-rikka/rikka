use std::sync::Arc;

use glam::Vec3;
use rikka_physics_cloth::{FigureId, Inputs};
use rikka_physics_tailor::{ClothAsset, Fastening, Grab, ParticlePick, PieceKey, PieceKind};

const REACH: f32 = 0.04;
const START: f32 = 0.5;
const MOVE: f32 = 1.0;
const HELD: f32 = 1.5;
const RAISED: f32 = 0.3;
const AWAY: f32 = 0.1;
const LOOSENING: f32 = 0.3;
const PULL: f32 = 2.0;
const OFF: f32 = 1.0;
const DRESSING: f32 = 0.5;
const LOWERED: f32 = 0.6;
const HIPS_AWAY: f32 = 0.06;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActKind {
    Lift,
    Undress,
}

impl ActKind {
    pub(crate) fn parse(name: &str) -> Option<ActKind> {
        Some(match name {
            "lift" => ActKind::Lift,
            "undress" => ActKind::Undress,
            _ => return None,
        })
    }

    pub(crate) fn span(self) -> f32 {
        match self {
            ActKind::Lift => START + MOVE + HELD + MOVE,
            ActKind::Undress => START + PULLED_ON + DRESSING + MOVE,
        }
    }
}

const DOWN: f32 = LOOSENING + PULL;
const PULLED_ON: f32 = DOWN + OFF + PULL;

fn lowered(since: f32) -> f32 {
    let going = (since - LOOSENING) / PULL;
    let coming = (PULLED_ON - since) / PULL;
    going.min(coming).clamp(0.0, 1.0)
}

struct Hand {
    pick: Arc<ParticlePick>,
    from: Vec3,
    to: Vec3,
    aside: Vec3,
}

impl Hand {
    fn grab(&self, id: u64, point: Vec3) -> Grab {
        Grab {
            id,
            pick: Arc::clone(&self.pick),
            point,
            strength: 1.0,
        }
    }
}

pub(crate) struct Act {
    kind: ActKind,
    piece: PieceKey,
    hands: Vec<Hand>,
}

impl Act {
    pub(crate) fn new(kind: ActKind, asset: &ClothAsset, forward: Vec3) -> Act {
        let piece = asset
            .pieces
            .iter()
            .filter(|piece| piece.kind == PieceKind::Sheet)
            .max_by_key(|piece| piece.particles.len())
            .expect("a garment to act on");
        let side = Vec3::Y.cross(forward).normalize_or_zero();
        let hands = [-1.0, 1.0]
            .into_iter()
            .filter_map(|hand| {
                let (toward, along, travel) = match kind {
                    ActKind::Lift => {
                        let toward = (forward + side * hand).normalize_or_zero();
                        (toward, -1.0, Vec3::Y * RAISED + toward * AWAY)
                    }
                    ActKind::Undress => (side * hand, 4.0, Vec3::NEG_Y * LOWERED),
                };
                let held = piece
                    .particles
                    .iter()
                    .filter(|particle| kind == ActKind::Undress || !particle.pinned)
                    .map(|particle| particle.rest)
                    .max_by(|one, two| {
                        let score = |at: &Vec3| at.dot(toward) + along * at.y;
                        score(one).total_cmp(&score(two))
                    })?;
                Some(Hand {
                    pick: Arc::new(asset.pick(held, REACH)?),
                    from: held,
                    to: held + travel,
                    aside: toward,
                })
            })
            .collect();
        println!("{kind:?} acts on {}", piece.name);
        Act {
            kind,
            piece: piece.key,
            hands,
        }
    }

    pub(crate) fn onto(&self, inputs: Inputs, figure: FigureId, elapsed: f32) -> Inputs {
        let since = elapsed - START;
        if since < 0.0 {
            return inputs;
        }
        match self.kind {
            ActKind::Lift if since < MOVE + HELD => {
                let share = (since / MOVE).min(1.0);
                self.hands
                    .iter()
                    .zip(1..)
                    .fold(inputs, |inputs, (hand, id)| {
                        inputs.grab(figure, hand.grab(id, hand.from.lerp(hand.to, share)))
                    })
            }
            ActKind::Lift => inputs,
            ActKind::Undress => {
                let hold = (1.0 - since / LOOSENING)
                    .max((since - PULLED_ON) / DRESSING)
                    .clamp(0.0, 1.0);
                let inputs = inputs.fasten(
                    figure,
                    Fastening {
                        piece: self.piece,
                        hold,
                    },
                );
                if since > PULLED_ON {
                    return inputs;
                }
                let share = lowered(since);
                let aside = HIPS_AWAY * (share * 8.0).min(1.0);
                self.hands
                    .iter()
                    .zip(1..)
                    .fold(inputs, |inputs, (hand, id)| {
                        let point = hand.from.lerp(hand.to, share) + hand.aside * aside;
                        inputs.grab(figure, hand.grab(id, point))
                    })
            }
        }
    }
}
