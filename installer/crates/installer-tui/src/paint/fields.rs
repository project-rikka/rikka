use installer_core::Layout;
use ratatui::{
    layout::{Position, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::{
    form::{Choice, Field, FieldId, Focus, Form, TextValue, Tone},
    paint::{Painter, editor},
};

const LABEL: usize = 18;

const INDENT: usize = 2;

pub(crate) enum Editing<'a> {
    Edit(&'a Layout),
    Preview(Layout),
}

pub(crate) struct Sheet<'a> {
    pub(crate) form: &'a Form,
    pub(crate) errors: &'a [(FieldId, String)],
    pub(crate) detail: &'a [(String, Tone)],
    pub(crate) layout: Option<&'a Editing<'a>>,
    pub(crate) focused: bool,
}

pub(crate) struct Rendered {
    pub(crate) lines: Vec<Line<'static>>,
    focus_row: usize,
    caret: Option<(usize, usize)>,
}

pub(crate) fn draw(painter: &mut Painter<'_, '_>, area: Rect, sheet: &Sheet<'_>) {
    let rendered = render(painter, sheet, area.width as usize);
    show(painter, area, rendered);
}

pub(crate) fn show(painter: &mut Painter<'_, '_>, area: Rect, rendered: Rendered) {
    let height = area.height as usize;
    let scroll = (rendered.focus_row + 2)
        .saturating_sub(height)
        .min(rendered.lines.len().saturating_sub(height));

    painter.render(
        Paragraph::new(rendered.lines).scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0)),
        area,
    );

    if let Some((row, column)) = rendered.caret
        && row >= scroll
        && row - scroll < height
    {
        painter.caret(Position::new(
            area.x + u16::try_from(column).unwrap_or(0),
            area.y + u16::try_from(row - scroll).unwrap_or(0),
        ));
    }
}

pub(crate) fn render(painter: &Painter<'_, '_>, sheet: &Sheet<'_>, width: usize) -> Rendered {
    let theme = painter.theme();
    let form = sheet.form;
    let mut out = Rendered {
        lines: Vec::new(),
        focus_row: 0,
        caret: None,
    };

    let fields = form.fields();
    for (index, field) in fields.iter().enumerate() {
        let focused = sheet.focused && form.focus() == Some(Focus::Field(index));
        if focused {
            out.focus_row = out.lines.len();
            out.caret = caret_of(field, out.lines.len(), painter);
        }

        if let Field::Editor { cursor, .. } = field
            && let Some(Editing::Edit(layout)) = sheet.layout
        {
            let start = out.lines.len();
            let (lines, row) = editor::lines(painter, layout, width, focused.then_some(*cursor));
            if focused {
                out.focus_row = start + row;
            }
            out.lines.extend(lines);
        } else {
            out.lines.extend(paint(field, focused, painter, width));
        }

        for (_, message) in sheet.errors.iter().filter(|(id, _)| *id == field.id()) {
            out.lines.push(Line::styled(
                format!(
                    "{}{} {}",
                    " ".repeat(INDENT + LABEL),
                    painter.glyphs().warning,
                    message
                ),
                Style::new().fg(theme.danger),
            ));
        }

        if gap_after(field, fields.get(index + 1)) {
            out.lines.push(Line::raw(""));
        }
    }

    if let Some(Editing::Preview(layout)) = sheet.layout {
        out.lines.push(Line::raw(""));
        out.lines
            .extend(editor::lines(painter, layout, width, None).0);
    }

    if !sheet.detail.is_empty() {
        out.lines.push(Line::raw(""));
    }
    for (text, tone) in sheet.detail {
        out.lines.push(Line::styled(
            format!(
                "{}{}",
                " ".repeat(INDENT),
                painter.fit(text, width.saturating_sub(INDENT))
            ),
            Style::new().fg(match tone {
                Tone::Plain => theme.muted,
                Tone::Warning => theme.warn,
                Tone::Danger => theme.danger,
            }),
        ));
    }
    out
}

fn gap_after(field: &Field, next: Option<&Field>) -> bool {
    !matches!(
        (field, next),
        (_, None)
            | (Field::Text { .. }, Some(Field::Text { .. }))
            | (Field::Checkbox { .. }, Some(Field::Checkbox { .. }))
    )
}

fn caret_of(field: &Field, row: usize, painter: &Painter<'_, '_>) -> Option<(usize, usize)> {
    let Field::Text { value, cursor, .. } = field else {
        return None;
    };
    let columns = match value {
        TextValue::Hidden(_) => cursor * painter.glyphs().mask.width(),
        TextValue::Plain(text) => text
            .chars()
            .take(*cursor)
            .filter_map(UnicodeWidthChar::width)
            .sum(),
    };
    Some((row, INDENT + LABEL + 2 + columns))
}

fn marker(painter: &Painter<'_, '_>, focused: bool) -> Span<'static> {
    let glyphs = painter.glyphs();
    let mark = if focused {
        glyphs.selected
    } else {
        glyphs.unselected
    };
    Span::styled(
        painter.pad(mark, INDENT),
        Style::new().fg(painter.theme().accent),
    )
}

fn paint(
    field: &Field,
    focused: bool,
    painter: &Painter<'_, '_>,
    width: usize,
) -> Vec<Line<'static>> {
    let theme = painter.theme();
    let glyphs = painter.glyphs();
    let label_style = if focused {
        Style::new().fg(theme.accent).add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(theme.text)
    };
    let value_style = Style::new().fg(theme.text);
    let box_style = Style::new().fg(if focused { theme.accent } else { theme.border });
    let room = width.saturating_sub(INDENT + LABEL + 4);

    match field {
        Field::Text {
            label,
            value,
            placeholder,
            ..
        } => {
            let shown = match value {
                TextValue::Hidden(secret) => glyphs.mask.repeat(secret.chars()),
                TextValue::Plain(text) => text.clone(),
            };
            let (text, style) = if shown.is_empty() {
                (placeholder.clone(), Style::new().fg(theme.muted))
            } else {
                (shown, value_style)
            };
            vec![Line::from(vec![
                marker(painter, focused),
                Span::styled(painter.pad(label, LABEL), label_style),
                Span::styled("[ ", box_style),
                Span::styled(painter.pad(&text, room), style),
                Span::styled(" ]", box_style),
            ])]
        }

        Field::Radio {
            label,
            options,
            index,
            ..
        } => {
            let option = |position: usize, choice: &Choice| {
                let chosen = position == *index;
                let style = match (chosen, focused) {
                    (true, true) => Style::new().fg(theme.accent).add_modifier(Modifier::BOLD),
                    (true, false) => Style::new().fg(theme.accent),
                    (false, _) => Style::new().fg(theme.muted),
                };
                Span::styled(
                    format!("{} {}   ", glyphs.radio(chosen), choice.label),
                    style,
                )
            };
            let spans: Vec<Span<'static>> = options
                .iter()
                .enumerate()
                .map(|(position, choice)| option(position, choice))
                .collect();
            let lead = vec![
                marker(painter, focused),
                Span::styled(painter.pad(label, LABEL), label_style),
            ];
            let across: usize = spans.iter().map(Span::width).sum();
            if INDENT + LABEL + across <= width {
                return vec![Line::from([lead, spans].concat())];
            }
            spans
                .into_iter()
                .enumerate()
                .map(|(position, span)| match position {
                    0 => Line::from([lead.clone(), vec![span]].concat()),
                    _ => Line::from(vec![Span::raw(" ".repeat(INDENT + LABEL)), span]),
                })
                .collect()
        }

        Field::Checkbox { label, on, .. } => vec![Line::from(vec![
            marker(painter, focused),
            Span::styled(
                glyphs.checkbox(*on),
                Style::new().fg(if *on { theme.accent } else { theme.muted }),
            ),
            Span::raw(" "),
            Span::styled(
                painter.fit(label, width.saturating_sub(INDENT + 6)),
                label_style,
            ),
        ])],

        Field::Dropdown {
            label,
            options,
            index,
            ..
        } => {
            let chosen = options.get(*index);
            let text = chosen
                .map(|choice| choice.label.clone())
                .unwrap_or_default();
            let note = chosen.map(|choice| choice.note.clone()).unwrap_or_default();
            vec![Line::from(vec![
                marker(painter, focused),
                Span::styled(painter.pad(label, LABEL), label_style),
                Span::styled("[ ", box_style),
                Span::styled(painter.pad(&text, room.saturating_sub(2)), value_style),
                Span::styled(format!("{} ]", glyphs.dropdown), box_style),
                Span::styled(
                    if note.is_empty() {
                        String::new()
                    } else {
                        format!("  {note}")
                    },
                    Style::new().fg(theme.muted),
                ),
            ])]
        }

        Field::List {
            label, rows, index, ..
        } => {
            let mut lines = vec![Line::from(vec![
                marker(painter, focused),
                Span::styled(painter.pad(label, LABEL), label_style),
            ])];
            if rows.is_empty() {
                lines.push(Line::styled(
                    format!("{}No disk found.", " ".repeat(INDENT + 2)),
                    Style::new().fg(theme.danger),
                ));
            }
            for (row, choice) in rows.iter().enumerate() {
                let chosen = row == *index;
                let style = match (chosen, focused) {
                    (true, true) => Style::new()
                        .fg(theme.on_accent)
                        .bg(theme.accent)
                        .add_modifier(Modifier::BOLD),
                    (true, false) => Style::new().fg(theme.accent),
                    (false, _) => Style::new().fg(theme.text),
                };
                let body = format!("{} {}", glyphs.radio(chosen), choice.label);
                let room = width.saturating_sub(INDENT + 2 + choice.note.width() + 2);
                lines.push(Line::from(vec![
                    Span::raw(" ".repeat(INDENT + 2)),
                    Span::styled(painter.pad(&body, room), style),
                    Span::styled(format!("  {}", choice.note), Style::new().fg(theme.muted)),
                ]));
            }
            lines
        }

        Field::Editor { .. } => Vec::new(),
    }
}
