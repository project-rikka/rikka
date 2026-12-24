use rikka_rk3d::PerformanceRank;

use super::assets::Assets;
use super::avatar::Avatar;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Counts {
    pub(super) physbones: usize,
    pub(super) physbone_transforms: usize,
    pub(super) colliders: usize,
    pub(super) global_colliders: usize,
    pub(super) collision_checks: usize,
    pub(super) contacts: usize,
    pub(super) constraints: usize,
    pub(super) constraint_depth: usize,
}

const NAMES: [&str; 11] = [
    "triangles",
    "skinned meshes",
    "material slots",
    "bones",
    "PhysBones",
    "bones PhysBones move",
    "PhysBone colliders",
    "PhysBone collision checks",
    "contacts",
    "constraints",
    "constraints in a row",
];

type Limits = [[usize; 11]; 4];

const DESKTOP: Limits = [
    [32_000, 1, 4, 75, 4, 16, 4, 32, 8, 100, 20],
    [70_000, 2, 8, 150, 8, 64, 8, 128, 16, 250, 50],
    [70_000, 8, 16, 256, 16, 128, 16, 256, 24, 300, 80],
    [70_000, 16, 32, 400, 32, 256, 32, 512, 32, 350, 100],
];
const MOBILE: Limits = [
    [7_500, 1, 1, 75, 0, 0, 0, 0, 2, 30, 5],
    [10_000, 1, 1, 90, 4, 16, 4, 16, 4, 60, 15],
    [15_000, 2, 2, 150, 6, 32, 8, 32, 8, 120, 35],
    [20_000, 2, 4, 150, 8, 64, 16, 64, 16, 150, 50],
];

fn place(rank: PerformanceRank) -> usize {
    match rank {
        PerformanceRank::Excellent => 0,
        PerformanceRank::Good => 1,
        PerformanceRank::Medium => 2,
        PerformanceRank::Poor => 3,
    }
}

pub(super) fn check(assets: &mut Assets<'_>, avatar: &Avatar, counts: &Counts, name: &str) {
    let document = assets.document;
    let Some(target) = &document.targets.vrchat else {
        return;
    };
    let model = &avatar.built.model;
    let meshes = || {
        model
            .nodes
            .iter()
            .filter_map(|node| Some((node, node.mesh?)))
    };
    let held = [
        meshes()
            .map(|(_, mesh)| model.mesh(mesh).indices.len() / 3)
            .sum(),
        meshes().filter(|(node, _)| node.skin.is_some()).count(),
        meshes()
            .map(|(_, mesh)| model.mesh(mesh).submeshes.len())
            .sum(),
        avatar.built.rig.len(),
        counts.physbones,
        counts.physbone_transforms,
        counts.colliders,
        counts.collision_checks,
        counts.contacts,
        counts.constraints,
        counts.constraint_depth,
    ];
    for (platform, rank, limits) in [
        ("", target.rank, &DESKTOP),
        (" for phones", target.mobile_rank, &MOBILE),
    ] {
        let Some(rank) = rank else {
            continue;
        };
        for ((what, held), most) in NAMES.iter().zip(held).zip(limits[place(rank)]) {
            if held > most {
                assets.lose(format!(
                    "\"{name}\" has {held} {what}, and the wanted rank{platform} allows {most}"
                ));
            }
        }
    }
}
