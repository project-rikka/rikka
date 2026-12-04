mod editor;
mod fields;
mod install;
mod overlay;
mod painter;
mod sidebar;
mod summary;

use installer_core::{Method, Step};
use installer_sys::Mode;
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Layout, Margin, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};

use crate::{
    app::App,
    form::{ButtonId, ButtonTone, FieldId, Focus, Form},
    overlay::Overlay,
};

pub(crate) use painter::Painter;

const SIDEBAR: u16 = 20;

const MINIMUM: (u16, u16) = (72, 20);

pub(crate) fn draw(frame: &mut Frame<'_>, app: &mut App) {
    let mut painter = Painter::new(frame, *app.theme(), *app.glyphs());
    let area = painter.area();
    if area.width < MINIMUM.0 || area.height < MINIMUM.1 {
        return too_small(&mut painter, area);
    }

    let [header, middle, actions, keys] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);
    let [left, right] =
        Layout::horizontal([Constraint::Length(SIDEBAR), Constraint::Min(1)]).areas(middle);

    paint_header(&mut painter, header, app);
    sidebar::draw(&mut painter, left, app, app.all_problems());
    body(&mut painter, right, app);
    let modal = app.overlay().is_some();
    buttons(&mut painter, actions, app.form(), !modal);
    paint_keys(&mut painter, keys, app);

    if let Some(overlay) = app.overlay() {
        overlay::draw(&mut painter, area, overlay);
    }
}

fn body(painter: &mut Painter<'_, '_>, area: Rect, app: &mut App) {
    let theme = painter.theme();
    let block = Block::new()
        .borders(Borders::ALL)
        .border_type(painter.glyphs().border)
        .border_style(Style::new().fg(theme.border))
        .title(Line::from(vec![
            Span::raw(" "),
            Span::styled(
                app.step().title(),
                Style::new().fg(theme.accent).add_modifier(Modifier::BOLD),
            ),
            Span::raw(" "),
        ]));
    let inner = block.inner(area).inner(Margin::new(1, 0));
    painter.render(block, area);

    match app.step() {
        Step::Summary => summary::draw(painter, inner, app),
        Step::Install => install::draw(painter, inner, app),
        _ => {
            let storage = &app.answers().storage;
            let layout = match (app.step(), storage.method) {
                (Step::Storage, Method::Manual) => Some(fields::Editing::Edit(&storage.manual)),
                (Step::Storage, Method::Erase) => {
                    storage.layout().ok().map(fields::Editing::Preview)
                }
                _ => None,
            };
            let sheet = fields::Sheet {
                form: app.form(),
                errors: &app.errors(),
                detail: &app.detail(),
                layout: layout.as_ref(),
                focused: app.overlay().is_none(),
            };
            fields::draw(painter, inner, &sheet);
        }
    }
}

pub(crate) fn buttons(painter: &mut Painter<'_, '_>, area: Rect, form: &Form, active: bool) {
    let theme = painter.theme();
    let focus = form.focus();
    let mut spans = Vec::new();
    for id in form.buttons() {
        let focused = active && focus == Some(Focus::Button(*id));
        let colour = match id.tone() {
            ButtonTone::Primary => theme.accent,
            ButtonTone::Danger => theme.danger,
            ButtonTone::Plain => theme.muted,
        };
        let style = match focused {
            true => Style::new()
                .fg(theme.on_accent)
                .bg(colour)
                .add_modifier(Modifier::BOLD),
            false => Style::new().fg(colour),
        };
        spans.push(Span::styled(format!("[ {} ]", label(*id, painter)), style));
        spans.push(Span::raw("  "));
    }
    painter.render(
        Paragraph::new(Line::from(spans)).alignment(Alignment::Right),
        area,
    );
}

fn label(id: ButtonId, painter: &Painter<'_, '_>) -> String {
    let glyphs = painter.glyphs();
    match id {
        ButtonId::Next => format!("{} {}", id.label(), glyphs.forward),
        ButtonId::Back => format!("{} {}", glyphs.back, id.label()),
        _ => id.label().to_owned(),
    }
}

fn paint_header(painter: &mut Painter<'_, '_>, area: Rect, app: &App) {
    let theme = painter.theme();
    let title = Line::from(vec![
        Span::styled(
            " Rikka ",
            Style::new()
                .fg(theme.on_accent)
                .bg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(" Installer", Style::new().fg(theme.muted)),
    ]);
    painter.render(Paragraph::new(title), area);

    let environment = app.environment();
    let mut facts = vec![
        if environment.uefi { "UEFI" } else { "BIOS" }.to_owned(),
        environment.memory.to_string(),
        format!("NixOS {}", environment.release),
        format!(
            "net {}",
            match environment.online {
                true => painter.glyphs().done,
                false => painter.glyphs().failed,
            }
        ),
    ];
    match environment.mode {
        Mode::Live => {}
        Mode::DryRun => facts.push("DRY RUN".to_owned()),
        Mode::Demo => facts.push("DEMO".to_owned()),
    }

    let style = if environment.mode.is_live() {
        Style::new().fg(theme.muted)
    } else {
        Style::new().fg(theme.on_accent).bg(theme.warn)
    };
    painter.render(
        Paragraph::new(Line::styled(
            format!(" {} ", facts.join(painter.glyphs().separator)),
            style,
        ))
        .alignment(Alignment::Right),
        area,
    );
}

fn paint_keys(painter: &mut Painter<'_, '_>, area: Rect, app: &App) {
    let muted = painter.theme().muted;
    let keys = keymap(app).replace(" · ", painter.glyphs().separator);
    painter.render(
        Paragraph::new(Line::styled(format!("  {keys}"), Style::new().fg(muted))),
        area,
    );
}

fn keymap(app: &App) -> &'static str {
    match app.overlay() {
        Some(Overlay::Picker(_)) => "type to filter · Up/Down choose · Enter pick · Esc close",
        Some(Overlay::Confirm(_)) => "Left/Right choose · y/n · Enter confirm · Esc cancel",
        Some(Overlay::Menu(_)) => "Up/Down choose · Enter run · Esc close",
        Some(Overlay::Partition(_)) => {
            "Tab/Up/Down move · Space select · Left/Right change · Enter OK · Esc cancel"
        }
        Some(Overlay::Help | Overlay::Notice(_)) => "any key closes",
        None => match app.step() {
            Step::Install if app.install().finished() => {
                "Up/Down/PgUp/PgDn log · Tab buttons · Enter press"
            }
            Step::Install => "Up/Down/PgUp/PgDn scroll the log · End follow · Ctrl-Q abort",
            Step::Summary => {
                "Up/Down scroll · Tab buttons · Enter install · Alt-B back · Ctrl-Q quit"
            }
            Step::Storage if app.form().is_focused(FieldId::Partitions) => {
                "Up/Down rows · Enter actions · Del delete · Tab next · Alt-B back · F1 help"
            }
            _ => {
                "Tab/Up/Down move · Space select · Left/Right change · Enter next · Alt-B back · F1 help"
            }
        },
    }
}

fn too_small(painter: &mut Painter<'_, '_>, area: Rect) {
    let danger = painter.theme().danger;
    painter.render(
        Paragraph::new(format!(
            "This terminal is too small. It needs at least {}x{}.",
            MINIMUM.0, MINIMUM.1
        ))
        .style(Style::new().fg(danger))
        .alignment(Alignment::Center),
        area,
    );
}
