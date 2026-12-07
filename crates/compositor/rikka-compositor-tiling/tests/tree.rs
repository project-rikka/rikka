use rikka_compositor_geometry::{Direction, Logical, Point, Rect};
use rikka_compositor_tiling::{Edges, Gaps, Preselection, Tree};

const GAPS: Gaps = Gaps {
    inner: 8,
    outer: 12,
};

const TIGHT: Gaps = Gaps { inner: 0, outer: 0 };

fn area() -> Rect<i32, Logical> {
    Rect::new((0, 40).into(), (1920, 1040).into())
}

fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect<i32, Logical> {
    Rect::new((x, y).into(), (w, h).into())
}

fn grown(count: u32) -> Tree<u32> {
    let mut tree = Tree::default();
    for window in 0..count {
        tree.insert(area(), window, None);
    }
    tree
}

fn tile_of(tree: &Tree<u32>, gaps: Gaps, window: u32) -> Rect<i32, Logical> {
    tree.tiles(area(), gaps)
        .into_iter()
        .find(|(tiled, _)| *tiled == window)
        .map(|(_, tile)| tile)
        .expect("window is tiled")
}

#[test]
fn tiles_fill_the_area_without_overlap() {
    for count in 1..=7 {
        let tree = grown(count);
        let tiles = tree.tiles(area(), TIGHT);
        assert_eq!(tiles.len(), count as usize);
        let covered: i64 = tiles
            .iter()
            .map(|(_, tile)| i64::from(tile.size.w) * i64::from(tile.size.h))
            .sum();
        assert_eq!(covered, 1920 * 1040, "{count} windows");
        for (index, (_, tile)) in tiles.iter().enumerate() {
            assert!(area().contains_rect(*tile), "{tile:?}");
            for (_, other) in &tiles[index + 1..] {
                assert!(!tile.overlaps(*other), "{tile:?} over {other:?}");
            }
        }
    }
}

#[test]
fn gaps_separate_tiles_and_screen_edges() {
    let tiles = grown(4).tiles(area(), GAPS);
    let inside = Rect::new((12, 52).into(), (1896, 1016).into());
    for (index, (_, tile)) in tiles.iter().enumerate() {
        assert!(inside.contains_rect(*tile), "{tile:?}");
        for (_, other) in &tiles[index + 1..] {
            let apart_x = (tile.loc.x - (other.loc.x + other.size.w))
                .max(other.loc.x - (tile.loc.x + tile.size.w));
            let apart_y = (tile.loc.y - (other.loc.y + other.size.h))
                .max(other.loc.y - (tile.loc.y + tile.size.h));
            assert!(apart_x.max(apart_y) >= GAPS.inner, "{tile:?} and {other:?}");
        }
    }
    assert_eq!(tiles[0].1.loc, Point::from((12, 52)));
}

#[test]
fn arrival_is_where_the_window_lands() {
    let mut tree = Tree::default();
    for window in 0..6 {
        let next_to = (window == 4).then_some(&1);
        let arrival = tree.arrival(area(), GAPS, next_to);
        tree.insert(area(), window, next_to);
        assert_eq!(tile_of(&tree, GAPS, window), arrival, "window {window}");
    }
}

#[test]
fn removed_window_leaves_its_space_to_the_rest() {
    let mut tree = grown(5);
    assert!(tree.remove(&2));
    assert!(!tree.remove(&2));
    assert_eq!(tree.windows(), vec![0, 1, 3, 4]);
    for window in [0, 1, 3] {
        assert!(tree.remove(&window));
    }
    assert_eq!(tile_of(&tree, TIGHT, 4), area());
    assert!(tree.remove(&4));
    assert!(tree.is_empty());
}

#[test]
fn dragged_edge_moves_the_shared_split() {
    let mut tree = grown(2);
    let (left, right) = (tile_of(&tree, TIGHT, 0), tile_of(&tree, TIGHT, 1));
    assert_eq!((left.size.w, right.size.w), (960, 960));

    assert!(tree.resize(area(), TIGHT, &0, Edges::RIGHT, Point::from((96.0, 0.0))));
    assert_eq!(tile_of(&tree, TIGHT, 0).size.w, 1056);
    assert_eq!(tile_of(&tree, TIGHT, 1).size.w, 864);

    assert!(!tree.resize(area(), TIGHT, &0, Edges::LEFT, Point::from((96.0, 0.0))));
    assert!(!tree.resize(area(), TIGHT, &0, Edges::BOTTOM, Point::from((0.0, 96.0))));

    assert!(tree.resize(area(), TIGHT, &1, Edges::LEFT, Point::from((9000.0, 0.0))));
    assert_eq!(tile_of(&tree, TIGHT, 1).size.w, 96);
    assert!(!tree.resize(area(), TIGHT, &1, Edges::LEFT, Point::from((50.0, 0.0))));
}

#[test]
fn swapped_windows_trade_tiles() {
    let mut tree = grown(3);
    let (first, last) = (tile_of(&tree, GAPS, 0), tile_of(&tree, GAPS, 2));
    assert!(tree.swap(&0, &2));
    assert_eq!(tile_of(&tree, GAPS, 0), last);
    assert_eq!(tile_of(&tree, GAPS, 2), first);
    assert!(!tree.swap(&0, &0));
    assert!(!tree.swap(&0, &9));
}

#[test]
fn preselected_side_receives_the_next_window() {
    let mut tree = grown(2);
    assert!(tree.preselect(&1, Direction::Up));
    let arrival = tree.arrival(area(), TIGHT, Some(&1));
    tree.insert(area(), 2, Some(&1));
    assert_eq!(tile_of(&tree, TIGHT, 2), rect(960, 40, 960, 520));
    assert_eq!(tile_of(&tree, TIGHT, 2), arrival);
    assert_eq!(tile_of(&tree, TIGHT, 1), rect(960, 560, 960, 520));
    assert_eq!(tree.preselection(), None);
}

#[test]
fn preselection_waits_for_its_window_and_toggles_off() {
    let mut tree = grown(2);
    assert!(tree.preselect(&0, Direction::Left));
    tree.insert(area(), 2, Some(&1));
    let waiting = Preselection {
        window: 0,
        direction: Direction::Left,
    };
    assert_eq!(tree.preselection(), Some(&waiting));

    tree.insert(area(), 3, None);
    assert_eq!(tile_of(&tree, TIGHT, 3), rect(0, 40, 480, 1040));
    assert_eq!(tile_of(&tree, TIGHT, 0), rect(480, 40, 480, 1040));

    assert!(tree.preselect(&0, Direction::Down));
    assert!(tree.preselect(&0, Direction::Down));
    assert_eq!(tree.preselection(), None);
    assert!(tree.preselect(&0, Direction::Down));
    assert!(tree.remove(&0));
    assert_eq!(tree.preselection(), None);
    assert!(!tree.preselect(&9, Direction::Up));
}

#[test]
fn inserted_toward_lands_on_the_named_side() {
    let mut tree = grown(2);
    tree.insert_toward(area(), 2, &0, Direction::Up);
    assert_eq!(tile_of(&tree, TIGHT, 2), rect(0, 40, 960, 520));
    assert_eq!(tile_of(&tree, TIGHT, 0), rect(0, 560, 960, 520));
}

#[test]
fn toggled_split_stacks_and_swapped_split_trades_sides() {
    let mut tree = grown(2);
    assert!(tree.toggle_split(&1));
    assert_eq!(tile_of(&tree, TIGHT, 0), rect(0, 40, 1920, 520));
    assert_eq!(tile_of(&tree, TIGHT, 1), rect(0, 560, 1920, 520));
    assert!(tree.swap_split(&0));
    assert_eq!(tile_of(&tree, TIGHT, 1), rect(0, 40, 1920, 520));
    assert_eq!(tile_of(&tree, TIGHT, 0), rect(0, 560, 1920, 520));

    let mut alone = grown(1);
    assert!(!alone.toggle_split(&0));
    assert!(!alone.swap_split(&0));
}

#[test]
fn window_moved_to_root_takes_its_whole_half() {
    let mut tree = grown(4);
    assert!(!tree.move_to_root(&0));
    assert!(tree.move_to_root(&3));
    assert_eq!(tile_of(&tree, TIGHT, 3), rect(960, 40, 960, 1040));
    assert_eq!(tile_of(&tree, TIGHT, 0), rect(0, 40, 480, 1040));
    assert_eq!(tile_of(&tree, TIGHT, 1), rect(480, 40, 480, 520));
    assert_eq!(tile_of(&tree, TIGHT, 2), rect(480, 560, 480, 520));
    assert!(!tree.move_to_root(&3));
}

#[test]
fn equalized_splits_return_to_halves() {
    let mut tree = grown(3);
    assert!(!tree.equalize());
    assert!(tree.resize(area(), TIGHT, &0, Edges::RIGHT, Point::from((96.0, 0.0))));
    assert!(tree.resize(area(), TIGHT, &1, Edges::BOTTOM, Point::from((0.0, 104.0))));
    assert!(tree.equalize());
    assert_eq!(tile_of(&tree, TIGHT, 0), rect(0, 40, 960, 1040));
    assert_eq!(tile_of(&tree, TIGHT, 1), rect(960, 40, 960, 520));
}
