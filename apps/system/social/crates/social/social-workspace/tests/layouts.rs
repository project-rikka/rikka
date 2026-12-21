use social_kit::Address;
use social_workspace::{Axis, Layouts, Opened, SeatId, SeatOrder, Tree};

fn pair() -> Tree<Opened> {
    Tree::Split {
        axis: Axis::Row,
        ratio: 0.6,
        first: Box::new(Tree::Leaf(Opened::Service {
            service: "youtube".to_owned(),
            address: Some(Address::new(None, "https://www.youtube.com/watch?v=a")),
        })),
        second: Box::new(Tree::Leaf(Opened::Inbox)),
    }
}

#[test]
fn layouts_survive_reopening() {
    let folder = tempfile::tempdir().expect("temporary folder");
    let mut layouts = Layouts::open(folder.path());
    layouts.remember(pair());
    assert!(layouts.mark_read(["x:a:1:5".to_owned(), "x:a:2:6".to_owned()]));
    assert!(!layouts.mark_read(["x:a:1:5".to_owned()]));
    layouts.set_quiet(true);
    layouts.set_guest("youtube", true);
    layouts.set_guest("bilibili", true);
    layouts.set_guest("bilibili", false);
    let mut seats = SeatOrder::default();
    let listed = ["x", "youtube"].map(|service| SeatId {
        service: service.to_owned(),
        account: None,
    });
    seats.move_rows(&listed, 1..2, 0);
    layouts.set_seats(seats.clone());
    layouts.save().expect("saved");
    let reopened = Layouts::open(folder.path());
    assert_eq!(reopened.last(), Some(&pair()));
    assert!(reopened.has_read("x:a:1:5"));
    assert!(reopened.has_read("x:a:2:6"));
    assert!(!reopened.has_read("x:a:1:6"));
    assert!(reopened.is_quiet());
    assert!(reopened.has_guest("youtube"));
    assert!(!reopened.has_guest("bilibili"));
    assert_eq!(reopened.seats(), &seats);
}
