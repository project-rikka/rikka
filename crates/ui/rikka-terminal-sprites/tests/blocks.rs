use crate::{CELLS, drawn};

#[test]
fn halves_and_quadrants_tile_the_cell_exactly() {
    let pairs = [('▀', '▄'), ('▌', '▐'), ('▘', '▟'), ('▚', '▞'), ('▔', '▇')];
    for cell in CELLS {
        for (first, second) in pairs {
            let (first_drawn, second_drawn) = (drawn(first, cell), drawn(second, cell));
            for (index, (a, b)) in first_drawn
                .alpha()
                .iter()
                .zip(second_drawn.alpha())
                .enumerate()
            {
                assert_eq!(
                    u16::from(*a) + u16::from(*b),
                    255,
                    "{first:?} and {second:?} at {cell:?} overlap or leave a gap at pixel {index}",
                );
            }
        }
        assert!(drawn('█', cell).alpha().iter().all(|alpha| *alpha == 255));
    }
}

fn inked(glyph: char, cell: (u32, u32)) -> u32 {
    drawn(glyph, cell)
        .alpha()
        .iter()
        .map(|alpha| u32::from(*alpha))
        .sum()
}

#[test]
fn eighths_never_shrink_and_span_the_cell() {
    for cell in CELLS {
        let lower: Vec<u32> = ('▁'..='█').map(|glyph| inked(glyph, cell)).collect();
        let left: Vec<u32> = ('▉'..='▏').rev().map(|glyph| inked(glyph, cell)).collect();
        for (family, sums) in [("lower", &lower), ("left", &left)] {
            assert!(
                sums.windows(2).all(|pair| pair[0] <= pair[1]) && sums[0] > 0,
                "{family} eighths at {cell:?}: {sums:?}"
            );
        }
        assert!(lower[0] < lower[lower.len() - 1] && left[0] < left[left.len() - 1]);
    }
}
