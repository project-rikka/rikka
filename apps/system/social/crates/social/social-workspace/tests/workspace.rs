use social_workspace::{Axis, Direction, MOST_PANES, Side, Tree, Workspace};

#[test]
fn split_stops_at_the_most_panes() {
    let mut workspace = Workspace::new();
    let first = workspace.focus();
    for _ in 1..MOST_PANES {
        let pane = workspace.split(workspace.focus(), Side::Right);
        assert!(pane.is_some());
        assert_eq!(Some(workspace.focus()), pane);
    }
    assert!(workspace.is_full());
    assert_eq!(workspace.split(first, Side::Bottom), None);
    assert_eq!(workspace.panes().len(), MOST_PANES);
}

#[test]
fn closing_gives_room_to_the_sibling() {
    let mut workspace = Workspace::new();
    let left = workspace.focus();
    let right = workspace.split(left, Side::Right).expect("split");
    let below = workspace.split(right, Side::Bottom).expect("split");
    assert!(workspace.close(below));
    assert_eq!(workspace.panes(), [left, right]);
    assert_eq!(workspace.focus(), right);
    assert!(workspace.close(right));
    assert!(!workspace.close(left));
    assert_eq!(workspace.tree(), &Tree::Leaf(left));
}

#[test]
fn neighbours_follow_the_layout() {
    let mut workspace = Workspace::new();
    let left = workspace.focus();
    let right = workspace.split(left, Side::Right).expect("split");
    let lower = workspace.split(right, Side::Bottom).expect("split");
    assert_eq!(workspace.neighbour(left, Direction::Right), Some(right));
    assert_eq!(workspace.neighbour(lower, Direction::Left), Some(left));
    assert_eq!(workspace.neighbour(lower, Direction::Up), Some(right));
    assert_eq!(workspace.neighbour(left, Direction::Left), None);
}

#[test]
fn extents_share_the_room_by_ratio() {
    let mut workspace = Workspace::new();
    let left = workspace.focus();
    let right = workspace.split(left, Side::Right).expect("split");
    let lower = workspace.split(right, Side::Bottom).expect("split");
    let extents = workspace.extents(1000.0, 800.0, 6.0);
    assert_eq!(
        extents,
        [
            (left, 497.0, 800.0),
            (right, 497.0, 397.0),
            (lower, 497.0, 397.0)
        ]
    );
}

#[test]
fn placing_moves_a_pane_beside_another() {
    let mut workspace = Workspace::new();
    let a = workspace.focus();
    let b = workspace.split(a, Side::Right).expect("split");
    let c = workspace.split(b, Side::Right).expect("split");
    assert!(workspace.place(c, a, Side::Top));
    assert_eq!(workspace.panes(), [c, a, b]);
    assert!(workspace.swap(a, b));
    assert_eq!(workspace.panes(), [c, b, a]);
}

#[test]
fn arrangement_round_trips_through_json() {
    let mut workspace = Workspace::new();
    let left = workspace.focus();
    let right = workspace.split(left, Side::Right).expect("split");
    workspace.split(right, Side::Bottom);
    let shape = workspace.tree().map(|pane| format!("{pane:?}"));
    let json = serde_json::to_string(&shape).expect("encoded");
    let read: Tree<String> = serde_json::from_str(&json).expect("decoded");
    let mut restored = Workspace::new();
    let panes = restored.arrange(&read).expect("arranged");
    assert_eq!(panes.len(), 3);
    assert_eq!(*panes[0].1, shape.leaves()[0].clone());
    assert_eq!(restored.panes().len(), 3);
    assert!(!restored.holds(left));
    assert_eq!(restored.focus(), restored.panes()[0]);
}

#[test]
fn arrangement_with_too_many_panes_is_refused() {
    let leaf = |name: &str| Box::new(Tree::Leaf(name.to_owned()));
    let half = |a: &str, b: &str| {
        Box::new(Tree::Split {
            axis: Axis::Row,
            ratio: 0.5,
            first: leaf(a),
            second: leaf(b),
        })
    };
    let five = Tree::Split {
        axis: Axis::Column,
        ratio: f32::NAN,
        first: half("a", "b"),
        second: Box::new(Tree::Split {
            axis: Axis::Row,
            ratio: 0.5,
            first: half("c", "d"),
            second: leaf("e"),
        }),
    };
    let mut workspace = Workspace::new();
    let before = workspace.clone();
    assert!(workspace.arrange(&five).is_none());
    assert_eq!(workspace, before);
}
