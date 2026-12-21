use social_kit::Address;
use social_workspace::{Axis, Layouts, Opened, Tree};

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
    layouts.see(42);
    layouts.see(7);
    layouts.set_quiet(true);
    layouts.set_guest("youtube", true);
    layouts.set_guest("bilibili", true);
    layouts.set_guest("bilibili", false);
    layouts.save().expect("saved");
    let reopened = Layouts::open(folder.path());
    assert_eq!(reopened.last(), Some(&pair()));
    assert_eq!(reopened.seen(), 42);
    assert!(reopened.is_quiet());
    assert!(reopened.has_guest("youtube"));
    assert!(!reopened.has_guest("bilibili"));
}
