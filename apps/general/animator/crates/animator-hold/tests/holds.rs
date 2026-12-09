use animator_body::Side;
use animator_hold::{Hold, HoldTarget, Holder, Holds};
use rikka_model_core::glam::Vec3;

fn skirt() -> HoldTarget {
    HoldTarget {
        figure: None,
        at: Vec3::new(0.1, 0.7, 0.05),
        reach: 0.05,
    }
}

fn hand(side: Side, from: u32) -> Hold {
    Hold::new(Holder::Hand(side), skirt(), from)
}

#[test]
fn regrab_releases_previous_hold() {
    let mut holds = Holds::default();
    holds.lay(hand(Side::Left, 10));
    holds.lay(hand(Side::Right, 12));
    let later = holds.lay(hand(Side::Left, 30));
    assert_eq!(holds.len(), 3);
    let left: Vec<(u32, Option<u32>)> = holds
        .iter()
        .filter(|hold| hold.hand() == Some(Side::Left))
        .map(|hold| (hold.from, hold.until))
        .collect();
    assert_eq!(left, [(10, Some(30)), (30, None)]);
    assert_eq!(holds.get(later).map(|hold| hold.from), Some(30));
    assert_eq!(holds.holding(35).count(), 2, "the right hand still holds");

    let earlier = holds.lay(hand(Side::Left, 5));
    assert_eq!(holds.get(earlier).and_then(|hold| hold.until), Some(10));
    assert_eq!(
        holds.get(later).map(|hold| hold.from),
        Some(30),
        "laying an earlier hold leaves the ids of the others"
    );
    holds.lay(hand(Side::Left, 30));
    assert_eq!(
        holds
            .iter()
            .filter(|hold| hold.hand() == Some(Side::Left))
            .count(),
        3,
        "a grab on the same frame replaces the one there"
    );
}

#[test]
fn retime_clamps_between_neighbour_holds() {
    let mut holds = Holds::default();
    holds.lay(Hold {
        until: Some(20),
        ..hand(Side::Left, 10)
    });
    holds.lay(hand(Side::Left, 50));
    let middle = holds.lay(Hold {
        until: Some(40),
        ..hand(Side::Left, 30)
    });
    holds.retime(middle, 5, Some(70));
    let hold = holds.get(middle).expect("the moved hold keeps its id");
    assert_eq!((hold.from, hold.until), (20, Some(50)));
    holds.retime(middle, 45, Some(30));
    assert_eq!(
        holds.get(middle).map(|hold| (hold.from, hold.until)),
        Some((20, Some(50))),
        "a backwards span is refused"
    );
}
