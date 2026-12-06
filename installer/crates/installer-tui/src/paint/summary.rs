use installer_core::{
    Answers, BASE_PACKAGES, BINARY_CACHE, Change, KERNEL_PACKAGES, Offer, RIKKA_FLAKE,
    RIKKA_NIXPKGS, Storage,
};
use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::{app::App, glyphs::Glyphs, paint::Painter};

const KEY: usize = 18;

pub(super) fn draw(painter: &mut Painter<'_, '_>, area: Rect, app: &mut App) {
    let mut sheet = Sheet::new(painter);
    let answers = app.answers();

    locale(&mut sheet, answers);
    storage(&mut sheet, answers);
    system(&mut sheet, answers);
    configuration(&mut sheet, answers);
    warnings(&mut sheet, app);

    let lines = sheet.finish();
    app.clamp_summary(lines.len(), area.height as usize);
    let scroll = u16::try_from(app.summary_scroll()).unwrap_or(u16::MAX);
    painter.render(Paragraph::new(lines).scroll((scroll, 0)), area);
}

fn locale(sheet: &mut Sheet<'_, '_, '_>, answers: &Answers) {
    sheet.heading("Locale and input");
    sheet.row("Locale", answers.locale.name);
    if answers.english_messages && !answers.locale.english {
        sheet.row("Messages", "en_US.UTF-8");
    }
    sheet.row("Keyboard", answers.keyboard.label);
    sheet.row("Input methods", &input_methods(answers));
    sheet.row("Time zone", &answers.timezone);
}

fn storage(sheet: &mut Sheet<'_, '_, '_>, answers: &Answers) {
    sheet.heading("Storage");
    let storage = &answers.storage;
    sheet.row("Method", storage.method.label());
    let layout = match storage.layout() {
        Ok(layout) => layout,
        Err(error) => return sheet.message(&error.to_string(), sheet.danger()),
    };
    let changes = layout.changes();
    let mut first = true;
    for change in &changes {
        let style = match change.destroys() {
            true => sheet.danger(),
            false => sheet.plain(),
        };
        let key = match first {
            true => "Changes",
            false => "",
        };
        first = false;
        sheet.styled_row(key, &change.to_string(), style);
    }
    if changes
        .iter()
        .all(|change| matches!(change, Change::Mount { .. }))
    {
        sheet.note("no partition is created, deleted or formatted");
    }
    sheet.row(
        "Swap",
        &match storage.zram {
            true => format!("zram (up to {}% of RAM)", Storage::ZRAM_PERCENT),
            false => "none in memory".to_owned(),
        },
    );
}

fn system(sheet: &mut Sheet<'_, '_, '_>, answers: &Answers) {
    sheet.heading("System");
    sheet.row("Hostname", &answers.hostname);
    sheet.row("User", &account(answers));
    sheet.row(
        "Root",
        match answers.set_root_password {
            true => "password set",
            false => "no login; sudo only",
        },
    );
    sheet.row("nixpkgs", &format!("unstable, follows {RIKKA_NIXPKGS}"));
    sheet.row("stateVersion", &answers.release);
    sheet.row("Kernel", KERNEL_PACKAGES);
    graphics(sheet, answers);
    sheet.row("OpenSSH", &ssh(answers, &sheet.glyphs()));
    sheet.row("Always on", "NetworkManager, firewall, flakes, weekly GC");
    if answers.sudo_rs {
        sheet.row("sudo", "sudo-rs");
    }
}

fn configuration(sheet: &mut Sheet<'_, '_, '_>, answers: &Answers) {
    sheet.heading("Configuration");
    sheet.row("Yours", "/etc/nixos/{flake,configuration}.nix");
    sheet.row(
        "Rikka",
        "/etc/nixos/rikka/{apps,boot,desktop,ime,nix,packages,system}.nix",
    );
    sheet.row("Distribution", RIKKA_FLAKE);
    sheet.row("Binary cache", BINARY_CACHE.substituter);
    sheet.row("Apps", &apps(answers));
    sheet.row("Packages", &BASE_PACKAGES.join(" "));
    sheet.row("Login", &format!("Rikka on tty1 as {}", answers.username));
    sheet.note("console login when the session exits");
    sheet.row("fcitx5 addons", &packages(answers));
    sheet.row(
        "Unfree",
        match answers.allow_unfree {
            true => "allowed",
            false => "refused",
        },
    );
}

fn apps(answers: &Answers) -> String {
    let names: Vec<&str> = answers
        .catalog
        .components()
        .iter()
        .filter(|component| {
            component.offer == Offer::Required || answers.apps.contains(&component.id)
        })
        .map(|component| component.name.as_str())
        .collect();
    names.join(", ")
}

fn warnings(sheet: &mut Sheet<'_, '_, '_>, app: &App) {
    let mark = sheet.glyphs().warning;
    for blocker in app.environment().blockers() {
        sheet.blank();
        sheet.message(&format!("{mark} {}", blocker.message), sheet.warn());
    }

    sheet.blank();
    sheet.message(
        &format!("{mark} Install writes the changes above to disk."),
        sheet.danger().add_modifier(Modifier::BOLD),
    );
}

fn graphics(sheet: &mut Sheet<'_, '_, '_>, answers: &Answers) {
    let mut cards = answers.graphics().into_iter();
    let Some(first) = cards.next() else {
        return;
    };
    sheet.row("Graphics", &first);
    for card in cards {
        sheet.note(&card);
    }
}

fn account(answers: &Answers) -> String {
    if answers.full_name.trim().is_empty() {
        answers.username.clone()
    } else {
        format!("{} ({})", answers.username, answers.full_name.trim())
    }
}

fn ssh(answers: &Answers, glyphs: &Glyphs) -> String {
    if !answers.openssh {
        return "off".to_owned();
    }
    let facts = if answers.ssh_password_auth {
        ["on", "passwords allowed", "no root login"]
    } else {
        ["on", "keys only", "no root login"]
    };
    facts.join(glyphs.separator)
}

fn input_methods(answers: &Answers) -> String {
    let titles: Vec<&str> = answers.input_methods().map(|addon| addon.title).collect();
    match titles.is_empty() {
        true => "none; the keyboard types directly".to_owned(),
        false => titles.join(", "),
    }
}

fn packages(answers: &Answers) -> String {
    match answers.addons.is_empty() {
        true => "none".to_owned(),
        false => answers.addons.join(" "),
    }
}

struct Sheet<'a, 'b, 'c> {
    painter: &'a Painter<'b, 'c>,
    lines: Vec<Line<'static>>,
}

impl<'a, 'b, 'c> Sheet<'a, 'b, 'c> {
    fn new(painter: &'a Painter<'b, 'c>) -> Self {
        Self {
            painter,
            lines: Vec::new(),
        }
    }

    fn glyphs(&self) -> Glyphs {
        self.painter.glyphs()
    }

    fn warn(&self) -> Style {
        Style::new().fg(self.painter.theme().warn)
    }

    fn danger(&self) -> Style {
        Style::new().fg(self.painter.theme().danger)
    }

    fn plain(&self) -> Style {
        Style::new().fg(self.painter.theme().text)
    }

    fn heading(&mut self, title: &'static str) {
        if !self.lines.is_empty() {
            self.blank();
        }
        self.lines.push(Line::styled(
            format!("  {title}"),
            Style::new()
                .fg(self.painter.theme().accent)
                .add_modifier(Modifier::BOLD),
        ));
    }

    fn row(&mut self, key: &str, value: &str) {
        let style = Style::new().fg(self.painter.theme().text);
        self.styled_row(key, value, style);
    }

    fn styled_row(&mut self, key: &str, value: &str, style: Style) {
        let theme = self.painter.theme();
        self.lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled(self.painter.pad(key, KEY), Style::new().fg(theme.muted)),
            Span::styled(value.to_owned(), style),
        ]));
    }

    fn note(&mut self, text: &str) {
        self.lines.push(Line::styled(
            format!("{}{text}", " ".repeat(KEY + 2)),
            Style::new().fg(self.painter.theme().muted),
        ));
    }

    fn message(&mut self, text: &str, style: Style) {
        self.lines.push(Line::styled(format!("  {text}"), style));
    }

    fn blank(&mut self) {
        self.lines.push(Line::raw(""));
    }

    fn finish(self) -> Vec<Line<'static>> {
        self.lines
    }
}
