use rikka_renderer::{Body, Joined};
use rikka_types::RoundedRect;

use super::placed::Piece;
use super::ring::Ring;

const LIMB_FILLETS: [u64; 2] = [1 << 62, 1 << 61];

const RING_FILLETS: [u64; 2] = [1 << 60, 1 << 59];

pub(super) fn pieces(
    shapes: &[(u64, RoundedRect)],
    ring: Option<&Ring>,
    into: &mut Vec<(u64, Piece)>,
) {
    let framed_as = |shape: RoundedRect| ring.filter(|ring| ring.holds(shape));
    into.clear();
    into.extend(shapes.iter().map(|&(key, shape)| {
        let body = Body {
            joined: None,
            framed: framed_as(shape).map(|ring| ring.framed),
        };
        (
            key,
            Piece {
                body,
                ..Piece::lone(shape)
            },
        )
    }));
    for host in 0..shapes.len() {
        for limb in 0..shapes.len() {
            if host == limb
                || into[host].1.body.joined.is_some()
                || into[limb].1.body.joined.is_some()
            {
                continue;
            }
            let Some(joined) = Joined::new(shapes[host].1, shapes[limb].1) else {
                continue;
            };
            let body = Body {
                joined: Some(joined),
                framed: into[host].1.body.framed,
            };
            into[host].1 = Piece {
                shape: joined.host(),
                hollow: None,
                body,
            };
            into[limb].1 = Piece {
                shape: joined.limb(),
                hollow: None,
                body,
            };
            let limb_key = shapes[limb].0;
            for (fillet, bit) in joined.fillets().into_iter().zip(LIMB_FILLETS) {
                if let Some((square, hollow)) = fillet {
                    into.push((limb_key ^ bit, Piece::fillet(square, hollow, body)));
                }
            }
        }
    }
    for &(key, shape) in shapes {
        let Some(ring) = framed_as(shape) else {
            continue;
        };
        for ((square, hollow), bit) in ring.fillets_of(shape).zip(RING_FILLETS) {
            let body = Body::from(ring.framed);
            into.push((key ^ bit, Piece::fillet(square, hollow, body)));
        }
    }
}
