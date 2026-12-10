use std::collections::BTreeMap;

use animator_sheet::Lane;

use crate::keys::Key;

const SAME: f32 = 1e-5;

pub fn opened(keys: Vec<Key>, at: u32, count: u32) -> Vec<Key> {
    keys.into_iter()
        .map(|key| match key.frame() >= at {
            true => {
                let frame = key.frame().saturating_add(count);
                key.with_frame(frame)
            }
            false => key,
        })
        .collect()
}

pub fn closed(keys: Vec<Key>, at: u32, count: u32) -> Vec<Key> {
    let gap = at..at.saturating_add(count);
    keys.into_iter()
        .filter(|key| !gap.contains(&key.frame()))
        .map(|key| match key.frame() >= gap.end {
            true => {
                let frame = key.frame() - count;
                key.with_frame(frame)
            }
            false => key,
        })
        .collect()
}

pub fn scaled(keys: Vec<Key>, from: u32, to: u32, ratio: f32) -> Vec<Key> {
    let ratio = match ratio.is_finite() && ratio > 0.0 {
        true => ratio,
        false => 1.0,
    };
    let (from, to) = (from.min(to), from.max(to));
    let stretched = |frame: u32| from + ((frame - from) as f32 * ratio).round() as u32;
    let moved = i64::from(stretched(to)) - i64::from(to);
    let mut laid: BTreeMap<(Lane, u32), Key> = BTreeMap::new();
    for key in keys {
        let frame = key.frame();
        let frame = match frame {
            frame if frame < from => frame,
            frame if frame <= to => stretched(frame),
            frame => (i64::from(frame) + moved).max(0) as u32,
        };
        let key = key.with_frame(frame);
        laid.insert((key.id().lane, frame), key);
    }
    laid.into_values().collect()
}

pub fn thinned(keys: Vec<Key>) -> Vec<Key> {
    let mut lanes: BTreeMap<Lane, Vec<Key>> = BTreeMap::new();
    for key in keys {
        lanes.entry(key.id().lane).or_default().push(key);
    }
    let mut kept = Vec::new();
    for (_, mut lane) in lanes {
        lane.sort_by_key(Key::frame);
        for at in 0..lane.len() {
            let repeats = at > 0 && same_value(&lane[at - 1], &lane[at]);
            let held = lane
                .get(at + 1)
                .is_none_or(|next| same_value(&lane[at], next));
            if !(repeats && held) {
                kept.push(lane[at].clone());
            }
        }
    }
    kept
}

fn close(one: f32, two: f32) -> bool {
    (one - two).abs() <= SAME
}

fn same_value(one: &Key, two: &Key) -> bool {
    match (one, two) {
        (Key::Bone(one), Key::Bone(two)) => {
            one.translation.abs_diff_eq(two.translation, SAME)
                && one.rotation.abs_diff_eq(two.rotation, SAME)
                && one.physics_off == two.physics_off
        }
        (Key::Morph(one), Key::Morph(two)) => close(one.weight, two.weight),
        (Key::Camera(one), Key::Camera(two)) => {
            close(one.distance, two.distance)
                && one.target.abs_diff_eq(two.target, SAME)
                && one.rotation.abs_diff_eq(two.rotation, SAME)
                && one.angle == two.angle
                && one.perspective == two.perspective
        }
        (Key::Prop(one), Key::Prop(two)) => close(one.value, two.value),
        (Key::Wind(one), Key::Wind(two)) => close(one.value, two.value),
        (Key::Sound(one), Key::Sound(two)) => close(one.value, two.value),
        (Key::Look(one), Key::Look(two)) => one.value == two.value,
        (one, two) => one.clone().with_frame(0) == two.clone().with_frame(0),
    }
}
