use std::cmp::Reverse;

use crate::navigation::toolbar::group::ToolPriority;

const TOLERANCE: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fit {
    Full,
    Compact,
    Hidden,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ItemWidth {
    pub(super) full: f32,
    pub(super) compact: Option<f32>,
}

#[derive(Clone, Debug)]
pub(super) enum Measure {
    Group {
        items: Vec<ItemWidth>,
        gap: f32,
        priority: ToolPriority,
        overflows: bool,
    },
    Flexible {
        least: f32,
    },
}

impl Measure {
    fn width(&self, fit: Fit) -> f32 {
        match self {
            Measure::Group { items, gap, .. } => {
                let items_width: f32 = items
                    .iter()
                    .map(|item| match fit {
                        Fit::Compact => item.compact.unwrap_or(item.full),
                        Fit::Full | Fit::Hidden => item.full,
                    })
                    .sum();
                items_width + gap * items.len().saturating_sub(1) as f32
            }
            Measure::Flexible { least } => *least,
        }
    }

    fn compacts(&self) -> bool {
        match self {
            Measure::Group { items, .. } => items.iter().any(|item| item.compact.is_some()),
            Measure::Flexible { .. } => false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Room {
    pub(super) inner: f32,
    pub(super) gap: f32,
    pub(super) divider: Option<f32>,
    pub(super) more: f32,
}

pub(super) fn fit(entries: &[Measure], room: &Room) -> Vec<Fit> {
    let mut fits = vec![Fit::Full; entries.len()];
    let groups: Vec<bool> = entries
        .iter()
        .map(|entry| matches!(entry, Measure::Group { .. }))
        .collect();
    let mut order: Vec<(ToolPriority, usize)> = entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| match entry {
            Measure::Group { priority, .. } => Some((*priority, index)),
            Measure::Flexible { .. } => None,
        })
        .collect();
    order.sort_by_key(|&(priority, index)| (priority, Reverse(index)));
    let compacting = order
        .iter()
        .filter(|(_, index)| entries[*index].compacts())
        .map(|&(_, index)| (index, Fit::Compact));
    let hiding = order
        .iter()
        .filter(|(priority, _)| *priority != ToolPriority::Pinned)
        .map(|&(_, index)| (index, Fit::Hidden));
    for (index, fit) in compacting.chain(hiding) {
        if needed(entries, &groups, &fits, room) <= room.inner + TOLERANCE {
            break;
        }
        fits[index] = fit;
    }
    fits
}

pub(super) fn divided(groups: &[bool], fits: &[Fit], divider: bool) -> Vec<bool> {
    let mut after_group = false;
    groups
        .iter()
        .zip(fits)
        .map(|(&group, &fit)| {
            if fit == Fit::Hidden {
                return false;
            }
            let divided = divider && group && after_group;
            after_group = group;
            divided
        })
        .collect()
}

fn overflows(entries: &[Measure], fits: &[Fit]) -> bool {
    entries.iter().zip(fits).any(|(entry, &fit)| {
        fit == Fit::Hidden
            && matches!(
                entry,
                Measure::Group {
                    overflows: true,
                    ..
                }
            )
    })
}

fn needed(entries: &[Measure], groups: &[bool], fits: &[Fit], room: &Room) -> f32 {
    let divided = divided(groups, fits, room.divider.is_some());
    let mut total = 0.0;
    let mut shown = 0_usize;
    for ((entry, &fit), &divided) in entries.iter().zip(fits).zip(&divided) {
        if fit == Fit::Hidden {
            continue;
        }
        total += entry.width(fit);
        if divided {
            total += room.divider.unwrap_or_default();
        }
        shown += 1;
    }
    if overflows(entries, fits) {
        total += room.more;
        shown += 1;
    }
    total + room.gap * shown.saturating_sub(1) as f32
}
