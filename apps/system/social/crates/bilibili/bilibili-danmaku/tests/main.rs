mod any_arrivals;

use std::sync::Arc;
use std::time::Duration;

use bilibili_danmaku::{Item, Kind, Settings, Stage};

const WIDTH: f32 = 1000.0;
const HEIGHT: f32 = 600.0;

fn item(id: u64, at_ms: u64, kind: Kind, text: &str) -> Item {
    Item {
        id,
        at: Duration::from_millis(at_ms),
        text: Arc::from(text),
        kind,
        size: 25.0,
        color: 0xFF_FFFF,
        weight: 5,
        own: false,
    }
}

fn measure(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size
}

fn frame(stage: &mut Stage, at_ms: u64, settings: &Settings) -> Vec<bilibili_danmaku::Placed> {
    stage.frame(
        Duration::from_millis(at_ms),
        WIDTH,
        HEIGHT,
        settings,
        &mut measure,
    )
}

#[test]
fn scrolling_comments_cross_from_right_to_left() {
    let mut stage = Stage::new();
    let settings = Settings::default();
    stage.extend([item(1, 1_000, Kind::Scroll, "hello")]);
    assert!(frame(&mut stage, 500, &settings).is_empty());
    let entered = frame(&mut stage, 1_000, &settings);
    assert_eq!(entered.len(), 1);
    assert_eq!(entered[0].x, WIDTH);
    let halfway = frame(&mut stage, 5_000, &settings);
    assert!((halfway[0].x - (WIDTH - 125.0) / 2.0).abs() < 1.0);
    assert!(frame(&mut stage, 9_000, &settings).is_empty());
}

#[test]
fn simultaneous_comments_take_separate_lanes_and_never_overlap() {
    let mut stage = Stage::new();
    let settings = Settings::default();
    stage.extend((0..5).map(|id| item(id, 0, Kind::Scroll, "same moment")));
    let placed = frame(&mut stage, 0, &settings);
    let mut rows: Vec<f32> = placed.iter().map(|placed| placed.y).collect();
    rows.dedup();
    assert_eq!(rows.len(), 5);
}

#[test]
fn full_area_drops_comments_unless_overlap_is_allowed() {
    let crowded: Vec<Item> = (0..40)
        .map(|id| item(id, 0, Kind::Scroll, "crowd"))
        .collect();
    let lanes = ((HEIGHT * 0.5) / (25.0 * 1.3)).floor() as usize;
    let mut stage = Stage::new();
    stage.extend(crowded.clone());
    assert_eq!(frame(&mut stage, 0, &Settings::default()).len(), lanes);
    let mut stage = Stage::new();
    stage.extend(crowded);
    let overlap = Settings {
        overlap: true,
        ..Settings::default()
    };
    assert_eq!(frame(&mut stage, 0, &overlap).len(), 40);
}

#[test]
fn fixed_comments_stay_centred_for_their_span() {
    let mut stage = Stage::new();
    let settings = Settings::default();
    stage.extend([
        item(1, 0, Kind::Top, "top"),
        item(2, 0, Kind::Bottom, "bottom"),
    ]);
    let placed = frame(&mut stage, 100, &settings);
    assert_eq!(placed.len(), 2);
    assert_eq!(placed[0].x, (WIDTH - 75.0) / 2.0);
    assert_eq!(placed[0].y, 0.0);
    assert!(placed[1].y > HEIGHT / 2.0);
    assert!(frame(&mut stage, 4_100, &settings).is_empty());
}

#[test]
fn filters_hide_kinds_words_and_light_weights() {
    let mut stage = Stage::new();
    let settings = Settings {
        top: false,
        least_weight: 3,
        words: vec!["spoiler".to_owned()],
        ..Settings::default()
    };
    let mut light = item(3, 0, Kind::Scroll, "light");
    light.weight = 1;
    let mut own = item(4, 0, Kind::Top, "mine");
    own.own = true;
    stage.extend([
        item(1, 0, Kind::Top, "hidden kind"),
        item(2, 0, Kind::Scroll, "big spoiler here"),
        light,
        own,
        item(5, 0, Kind::Scroll, "kept"),
    ]);
    let ids: Vec<u64> = frame(&mut stage, 0, &settings)
        .iter()
        .map(|placed| placed.id)
        .collect();
    assert_eq!(ids, vec![4, 5]);
}

#[test]
fn seeking_refills_the_screen_from_the_new_moment() {
    let mut stage = Stage::new();
    let settings = Settings::default();
    stage.extend([
        item(1, 1_000, Kind::Scroll, "early"),
        item(2, 60_000, Kind::Scroll, "late"),
    ]);
    assert_eq!(frame(&mut stage, 1_000, &settings).len(), 1);
    let after_seek = frame(&mut stage, 62_000, &settings);
    assert_eq!(
        after_seek
            .iter()
            .map(|placed| placed.id)
            .collect::<Vec<_>>(),
        vec![2]
    );
    let back = frame(&mut stage, 2_000, &settings);
    assert_eq!(
        back.iter().map(|placed| placed.id).collect::<Vec<_>>(),
        vec![1]
    );
}

#[test]
fn forgetting_drops_finished_comments_and_keeps_the_screen() {
    let mut stage = Stage::new();
    let settings = Settings::default();
    stage.extend((0..10).map(|id| item(id, id * 1_000, Kind::Scroll, "old")));
    stage.extend([item(100, 30_000, Kind::Scroll, "current")]);
    for at in (0..=30_000).step_by(1_000) {
        frame(&mut stage, at, &settings);
    }
    stage.forget_before(Duration::from_millis(30_000));
    assert_eq!(stage.len(), 1);
    let ids: Vec<u64> = frame(&mut stage, 30_100, &settings)
        .iter()
        .map(|placed| placed.id)
        .collect();
    assert_eq!(ids, vec![100]);
}

#[test]
fn late_arrivals_join_without_replaying_the_past() {
    let mut stage = Stage::new();
    let settings = Settings::default();
    stage.extend([item(1, 0, Kind::Scroll, "first")]);
    frame(&mut stage, 20_000, &settings);
    stage.extend([
        item(2, 20_100, Kind::Scroll, "live"),
        item(3, 10, Kind::Scroll, "old"),
    ]);
    let ids: Vec<u64> = frame(&mut stage, 20_200, &settings)
        .iter()
        .map(|placed| placed.id)
        .collect();
    assert_eq!(ids, vec![2]);
}
