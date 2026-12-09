use animator_cloth::{Mirror, Surface};

use crate::support::miku;

#[test]
fn mirror_pairs_are_symmetric() {
    let surface = Surface::rest(&miku());
    let mirror = Mirror::from_surface(&surface);
    let paired = (0..surface.len())
        .filter(|index| mirror.twin(*index).is_some())
        .count();
    assert!(
        paired * 10 >= surface.len() * 8,
        "{paired} of {} vertices",
        surface.len()
    );
    let lopsided = (0..surface.len())
        .filter_map(|index| Some((index, mirror.twin(index)?)))
        .filter(|(index, twin)| {
            let one = surface.points()[*index];
            let two = surface.points()[*twin];
            (one.x + two.x).abs() > 0.002
        })
        .count();
    assert_eq!(lopsided, 0);
}
