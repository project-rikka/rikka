mod fixture;

use std::collections::BTreeMap;

use glam::Vec3;
use rikka_spatial::PointTree;

use crate::support::Rng;

fn greedy_reference(points: &[Vec3], distance: f32) -> Vec<u32> {
    let mut marks = vec![-1i64; points.len()];
    for index in 0..points.len() {
        if marks[index] != -1 && marks[index] != index as i64 {
            continue;
        }
        let mut found = false;
        for other in 0..points.len() {
            if other != index && marks[other] == -1 {
                let offset = points[other] - points[index];
                if offset.x * offset.x + offset.y * offset.y + offset.z * offset.z
                    <= distance * distance
                {
                    marks[other] = index as i64;
                    found = true;
                }
            }
        }
        if found {
            marks[index] = index as i64;
        }
    }
    marks
        .iter()
        .enumerate()
        .map(|(index, &mark)| if mark < 0 { index as u32 } else { mark as u32 })
        .collect()
}

#[test]
fn find_duplicates_follows_index_order_semantics() {
    let mut rng = Rng::new(81);
    for round in 0..20 {
        let mut points: Vec<Vec3> = (0..1_500).map(|_| rng.vec3(-1.0, 1.0)).collect();
        for index in 0..300 {
            let source = points[rng.index(points.len())];
            points[index * 3] = source + rng.vec3(-0.01, 0.01);
        }
        let distance = 0.01 + round as f32 * 0.002;
        let duplicates = PointTree::new(points.iter().copied()).find_duplicates(distance);
        assert_eq!(
            duplicates.targets(),
            greedy_reference(&points, distance).as_slice()
        );
        for (index, &target) in duplicates.targets().iter().enumerate() {
            assert_eq!(
                duplicates.target(target),
                target,
                "chains never form ({index})"
            );
        }
    }
}

#[test]
fn find_duplicates_matches_blender_weld() {
    let fixture = fixture::load();
    let duplicates =
        PointTree::new(fixture.points.iter().copied()).find_duplicates(fixture.distance);
    let mut groups: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (index, &target) in duplicates.targets().iter().enumerate() {
        groups.entry(target).or_default().push(index as u32);
    }
    let mut merged: Vec<Vec<u32>> = groups
        .into_values()
        .filter(|group| group.len() > 1)
        .collect();
    merged.sort();
    assert_eq!(merged, fixture.weld_groups);
    for group in &fixture.weld_groups {
        assert!(
            group
                .iter()
                .all(|&member| duplicates.target(member) == group[0])
        );
    }
}
