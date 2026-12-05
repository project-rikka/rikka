use installer_core::{Content, DiskPlan, Layout, PartitionType, Planned, Slot};
use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};
use unicode_width::UnicodeWidthStr;

use crate::paint::Painter;

const INDENT: usize = 2;
const NODE: usize = 12;
const SIZE: usize = 8;
const TAG: usize = 7;

pub(crate) fn lines(
    painter: &Painter<'_, '_>,
    layout: &Layout,
    width: usize,
    cursor: Option<usize>,
) -> (Vec<Line<'static>>, usize) {
    let mut lines = Vec::new();
    let mut row = 0;
    let mut cursor_line = 0;

    for (index, plan) in layout.disks().iter().enumerate() {
        if index > 0 {
            lines.push(Line::raw(""));
        }
        let focused = cursor == Some(row);
        if focused {
            cursor_line = lines.len();
        }
        lines.push(header(painter, plan, width, focused));
        row += 1;

        let slots = plan.slots();
        let focused_slot = cursor
            .and_then(|at| at.checked_sub(row))
            .filter(|slot| *slot < slots.len());
        lines.push(bar(painter, layout, &slots, width, focused_slot));

        for slot in &slots {
            let focused = cursor == Some(row);
            if focused {
                cursor_line = lines.len();
            }
            lines.push(slot_line(painter, layout, slot, width, focused));
            row += 1;
        }
    }
    (lines, cursor_line)
}

fn marker(painter: &Painter<'_, '_>, focused: bool) -> Span<'static> {
    let glyphs = painter.glyphs();
    Span::styled(
        painter.pad(
            if focused {
                glyphs.selected
            } else {
                glyphs.unselected
            },
            INDENT,
        ),
        Style::new().fg(painter.theme().accent),
    )
}

fn header(
    painter: &Painter<'_, '_>,
    plan: &DiskPlan,
    width: usize,
    focused: bool,
) -> Line<'static> {
    let theme = painter.theme();
    let disk = plan.disk();
    let table = match plan.is_wiped() {
        true => "new GPT",
        false => disk.table.label(),
    };
    let facts = disk.facts(table);
    let model = match disk.model.is_empty() {
        true => String::new(),
        false => format!("  {}", disk.model),
    };
    let body = format!("{}  {}{model}", disk.name, disk.size);
    let note = format!("  {}", facts.join(painter.glyphs().separator));
    let room = width.saturating_sub(INDENT + note.width());

    let style = match focused {
        true => Style::new()
            .fg(theme.on_accent)
            .bg(theme.accent)
            .add_modifier(Modifier::BOLD),
        false => Style::new().fg(theme.text).add_modifier(Modifier::BOLD),
    };
    Line::from(vec![
        marker(painter, focused),
        Span::styled(painter.pad(&body, room), style),
        Span::styled(note, Style::new().fg(theme.muted)),
    ])
}

fn colour(painter: &Painter<'_, '_>, layout: &Layout, slot: &Slot<'_>) -> Color {
    let theme = painter.theme();
    match slot {
        Slot::Free(_) => theme.border,
        Slot::Partition(partition) => match layout.kind(partition) {
            PartitionType::Esp | PartitionType::Xbootldr => theme.accent,
            PartitionType::Swap => theme.warn,
            PartitionType::LinuxRoot
            | PartitionType::LinuxHome
            | PartitionType::LinuxFilesystem
            | PartitionType::Luks => theme.ok,
            PartitionType::MicrosoftReserved
            | PartitionType::MicrosoftData
            | PartitionType::WindowsRecovery
            | PartitionType::Other(_) => theme.muted,
        },
    }
}

fn bar(
    painter: &Painter<'_, '_>,
    layout: &Layout,
    slots: &[Slot<'_>],
    width: usize,
    focused: Option<usize>,
) -> Line<'static> {
    let room = width.saturating_sub(INDENT * 2);
    let sizes: Vec<u64> = slots
        .iter()
        .map(|slot| match slot {
            Slot::Free(extent) => extent.size,
            Slot::Partition(partition) => partition.extent.size,
        })
        .collect();
    let cells = apportion(&sizes, room);
    let glyphs = painter.glyphs();

    let mut spans = vec![Span::raw(" ".repeat(INDENT))];
    for (index, (slot, cells)) in slots.iter().zip(cells).enumerate() {
        let glyph = match slot {
            Slot::Free(_) => glyphs.free,
            Slot::Partition(_) => glyphs.used,
        };
        let style = match focused == Some(index) {
            true => Style::new().fg(painter.theme().text),
            false => Style::new().fg(colour(painter, layout, slot)),
        };
        spans.push(Span::styled(glyph.repeat(cells), style));
    }
    if slots.is_empty() {
        spans.push(Span::styled(
            glyphs.free.repeat(room),
            Style::new().fg(painter.theme().border),
        ));
    }
    Line::from(spans)
}

fn apportion(sizes: &[u64], room: usize) -> Vec<usize> {
    let total: u128 = sizes.iter().map(|size| u128::from(*size)).sum();
    if total == 0 || room < sizes.len() {
        return vec![usize::from(room >= sizes.len()); sizes.len()];
    }
    let spare = (room - sizes.len()) as u128;
    let mut cells: Vec<usize> = sizes
        .iter()
        .map(|size| 1 + (u128::from(*size) * spare / total) as usize)
        .collect();
    let used: usize = cells.iter().sum();
    if let Some(largest) = sizes
        .iter()
        .enumerate()
        .max_by_key(|(_, size)| **size)
        .map(|(index, _)| index)
    {
        cells[largest] += room.saturating_sub(used);
    }
    cells
}

fn slot_line(
    painter: &Painter<'_, '_>,
    layout: &Layout,
    slot: &Slot<'_>,
    width: usize,
    focused: bool,
) -> Line<'static> {
    let theme = painter.theme();
    let flexible = width.saturating_sub(INDENT + NODE + SIZE + TAG + 4);
    let usage_width = flexible * 11 / 20;
    let mount_width = flexible - usage_width;

    let (node, size, usage, mount, tag, tag_colour) = match slot {
        Slot::Free(extent) => (
            "free".to_owned(),
            extent.length().to_string(),
            String::new(),
            String::new(),
            "",
            theme.muted,
        ),
        Slot::Partition(partition) => {
            let (tag, tag_colour) = tag(partition, theme);
            (
                partition.short_node().to_owned(),
                partition.extent.length().to_string(),
                usage(layout, partition, painter.glyphs().separator),
                partition
                    .mount_points()
                    .iter()
                    .map(|(at, _)| *at)
                    .collect::<Vec<_>>()
                    .join(", "),
                tag,
                tag_colour,
            )
        }
    };

    let base = match (focused, slot) {
        (true, _) => Style::new()
            .fg(theme.on_accent)
            .bg(theme.accent)
            .add_modifier(Modifier::BOLD),
        (false, Slot::Free(_)) => Style::new().fg(theme.muted),
        (false, Slot::Partition(_)) => Style::new().fg(theme.text),
    };
    let text = format!(
        "{} {:>SIZE$} {} {}",
        painter.pad(&node, NODE),
        size,
        painter.pad(&usage, usage_width),
        painter.pad(&mount, mount_width),
    );
    Line::from(vec![
        marker(painter, focused),
        Span::styled(text, base),
        Span::styled(
            format!(" {}", painter.pad(tag, TAG)),
            Style::new().fg(tag_colour),
        ),
    ])
}

fn tag(partition: &Planned, theme: crate::theme::Theme) -> (&'static str, Color) {
    match (&partition.content, partition.is_new()) {
        (Content::Format(_), true) => ("new", theme.ok),
        (Content::Format(_), false) => ("format", theme.danger),
        (Content::Keep { mount: Some(_) }, _) => ("keep", theme.accent),
        (Content::Keep { mount: None }, _) => ("", theme.muted),
    }
}

fn usage(layout: &Layout, partition: &Planned, separator: &str) -> String {
    let kind = layout.kind(partition);
    let notable = matches!(
        kind,
        PartitionType::Esp
            | PartitionType::Xbootldr
            | PartitionType::MicrosoftReserved
            | PartitionType::WindowsRecovery
    );
    match &partition.content {
        Content::Keep { .. } => {
            let was = partition
                .was
                .as_ref()
                .map(|was| was.describe())
                .unwrap_or_default();
            match notable
                && partition
                    .was
                    .as_ref()
                    .is_some_and(|was| was.filesystem.is_some())
            {
                true => format!("{was}{separator}{}", kind.label()),
                false => was,
            }
        }
        Content::Format(format) => {
            let mut parts = vec![format.filesystem.label().to_owned()];
            if format.encrypt {
                parts.push("LUKS2".to_owned());
            }
            if notable {
                parts.push(kind.label().to_owned());
            }
            parts.join(separator)
        }
    }
}
