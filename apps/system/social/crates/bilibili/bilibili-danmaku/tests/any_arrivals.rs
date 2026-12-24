use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use bilibili_danmaku::{Item, Kind, Placed, Settings, Stage};
use rikka_test_property::{Property, Source};

use crate::{HEIGHT, WIDTH, measure};

const COMMENTS: usize = 60;
const TICK: Duration = Duration::from_millis(16);
const JITTER: Duration = Duration::from_millis(600);

#[derive(Clone, Debug)]
enum Step {
    Arrive(Vec<usize>),
    Forget,
    Play(u32),
    Seek(Duration),
}

fn item(source: &mut Source) -> Item {
    Item {
        id: 0,
        at: Duration::from_millis(source.int(0..=20_000)),
        text: Arc::from("字".repeat(source.int(0..=30))),
        kind: source.pick(&[Kind::Scroll, Kind::Reverse, Kind::Top, Kind::Bottom]),
        size: 25.0,
        color: 0xFF_FFFF,
        weight: 5,
        own: source.chance(0.1),
    }
}

fn step(source: &mut Source) -> Step {
    match source.below(4) {
        0 => Step::Play(source.int(1..=200)),
        1 => Step::Arrive(source.vec(0..=20, |source| source.below(COMMENTS))),
        2 => Step::Forget,
        _ => Step::Seek(Duration::from_millis(source.int(0..=20_000))),
    }
}

fn frame(stage: &mut Stage, now: Duration, settings: &Settings) -> Vec<Placed> {
    stage.frame(now, WIDTH, HEIGHT, settings, &mut measure)
}

fn span(kind: Kind, settings: &Settings) -> Duration {
    match kind {
        Kind::Scroll | Kind::Reverse => settings.crossing,
        Kind::Top | Kind::Bottom => settings.fixed,
    }
}

#[test]
fn any_arrivals_cross_once_and_apart() {
    Property::new().cases(512).check(
        |source| {
            let mut comments = source.vec(COMMENTS..=COMMENTS, item);
            for (id, comment) in comments.iter_mut().enumerate() {
                comment.id = id as u64;
            }
            (comments, source.vec(1..=30, step))
        },
        |(comments, steps)| {
            let settings = Settings::default();
            let mut stage = Stage::new();
            let mut arrived: HashMap<u64, Item> = HashMap::new();
            let mut left: HashSet<u64> = HashSet::new();
            let mut present: HashSet<u64> = HashSet::new();
            let mut now = Duration::ZERO;
            let mut started = false;
            for step in steps {
                match step {
                    Step::Arrive(chosen) => {
                        let items = chosen.iter().map(|chosen| comments[*chosen].clone());
                        stage.extend(items.clone());
                        arrived.extend(items.map(|item| (item.id, item)));
                        continue;
                    }
                    Step::Forget => {
                        if started {
                            stage.forget_before(now);
                            arrived.retain(|_, item| {
                                item.at + settings.crossing.max(settings.fixed) > now
                            });
                        }
                        continue;
                    }
                    Step::Seek(to) if to < now && now <= to + JITTER => continue,
                    Step::Seek(to) => {
                        now = to;
                        left.clear();
                        present.clear();
                    }
                    Step::Play(_) => {}
                }
                let ticks = match step {
                    Step::Play(ticks) => ticks,
                    _ => 1,
                };
                for _ in 0..ticks {
                    now += TICK;
                    started = true;
                    let placed = frame(&mut stage, now, &settings);
                    let shown: HashSet<u64> = placed.iter().map(|placed| placed.id).collect();
                    assert_eq!(shown.len(), placed.len(), "a comment is shown twice");
                    for item in arrived.values() {
                        let on_screen =
                            item.at <= now && now < item.at + span(item.kind, &settings);
                        assert!(on_screen || !shown.contains(&item.id));
                        assert!(
                            !(on_screen && item.own) || shown.contains(&item.id),
                            "own comment {} is missing at {now:?}",
                            item.id
                        );
                    }
                    left.extend(present.difference(&shown));
                    assert!(left.is_disjoint(&shown), "a comment came back");
                    present = shown;
                }
            }
        },
    );
}
