use social_workspace::{SeatId, SeatOrder};

fn seat(name: &str) -> SeatId {
    SeatId {
        service: "discord".to_owned(),
        account: Some(name.to_owned()),
    }
}

fn seats(names: &[&str]) -> Vec<SeatId> {
    names.iter().map(|name| seat(name)).collect()
}

fn arranged(order: &SeatOrder, names: &[&str]) -> Vec<SeatId> {
    order.arrange(seats(names), Clone::clone)
}

#[test]
fn no_order_keeps_the_listed_order() {
    assert_eq!(
        arranged(&SeatOrder::default(), &["a", "b", "c"]),
        seats(&["a", "b", "c"])
    );
}

#[test]
fn moved_seat_stays_moved_and_new_seats_follow() {
    let mut order = SeatOrder::default();
    order.move_rows(&seats(&["a", "b", "c"]), 2..3, 0);

    assert_eq!(
        arranged(&order, &["a", "b", "c", "d"]),
        seats(&["c", "a", "b", "d"])
    );
}

#[test]
fn unlisted_seat_returns_after_the_seat_it_followed() {
    let mut order = SeatOrder::default();
    order.move_rows(&seats(&["a", "b", "c", "d"]), 0..1, 4);
    let shown = arranged(&order, &["a", "b", "d"]);
    assert_eq!(shown, seats(&["b", "d", "a"]));

    order.move_rows(&shown, 2..3, 0);

    assert_eq!(
        arranged(&order, &["a", "b", "c", "d"]),
        seats(&["a", "b", "c", "d"])
    );
}

#[test]
fn forgotten_seat_no_longer_holds_a_place() {
    let mut order = SeatOrder::default();
    order.move_rows(&seats(&["a", "b", "c"]), 2..3, 0);

    assert!(order.forget(&seat("a")));
    assert!(!order.forget(&seat("a")));
    assert_eq!(arranged(&order, &["b", "c", "a"]), seats(&["c", "b", "a"]));
}

#[test]
fn guest_and_account_seats_are_told_apart() {
    let guest = SeatId {
        service: "youtube".to_owned(),
        account: None,
    };
    let account = SeatId {
        service: "youtube".to_owned(),
        account: Some("me".to_owned()),
    };
    let mut order = SeatOrder::default();
    order.move_rows(&[guest.clone(), account.clone()], 1..2, 0);

    assert_eq!(
        order.arrange(vec![guest.clone(), account.clone()], Clone::clone),
        [account, guest]
    );
}
