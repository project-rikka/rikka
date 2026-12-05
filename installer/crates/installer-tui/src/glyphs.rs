use ratatui::widgets::BorderType;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Glyphs {
    pub(crate) done: &'static str,
    pub(crate) current: &'static str,
    pub(crate) pending: &'static str,
    pub(crate) failed: &'static str,
    pub(crate) selected: &'static str,
    pub(crate) unselected: &'static str,
    pub(crate) checked: &'static str,
    pub(crate) unchecked: &'static str,
    pub(crate) chosen: &'static str,
    pub(crate) unchosen: &'static str,
    pub(crate) used: &'static str,
    pub(crate) back: &'static str,
    pub(crate) forward: &'static str,
    pub(crate) free: &'static str,
    pub(crate) dropdown: &'static str,
    pub(crate) warning: &'static str,
    pub(crate) mask: &'static str,
    pub(crate) ellipsis: &'static str,
    pub(crate) separator: &'static str,
    pub(crate) spinner: &'static [&'static str],
    pub(crate) border: BorderType,
}

const UNICODE: Glyphs = Glyphs {
    done: "✔",
    current: "▶",
    pending: "·",
    failed: "✘",
    selected: "▸",
    unselected: " ",
    checked: "[✓]",
    unchecked: "[ ]",
    chosen: "◉",
    unchosen: "○",
    used: "█",
    back: "‹",
    forward: "›",
    free: "░",
    dropdown: "▾",
    warning: "⚠",
    mask: "•",
    ellipsis: "…",
    separator: " · ",
    spinner: &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"],
    border: BorderType::Rounded,
};

const ASCII: Glyphs = Glyphs {
    done: "+",
    current: ">",
    pending: "-",
    failed: "!",
    selected: ">",
    unselected: " ",
    checked: "[x]",
    unchecked: "[ ]",
    chosen: "(*)",
    unchosen: "( )",
    used: "#",
    back: "<",
    forward: ">",
    free: ".",
    dropdown: "v",
    warning: "!",
    mask: "*",
    ellipsis: "...",
    separator: " | ",
    spinner: &["|", "/", "-", "\\"],
    border: BorderType::Plain,
};

impl Glyphs {
    #[must_use]
    pub(crate) fn for_terminal(term: &str, lang: &str) -> Self {
        let utf8 = lang.to_ascii_uppercase().contains("UTF-8")
            || lang.to_ascii_uppercase().contains("UTF8");
        if term == "linux" || !utf8 {
            ASCII
        } else {
            UNICODE
        }
    }

    #[must_use]
    pub(crate) fn ascii() -> Self {
        ASCII
    }

    #[must_use]
    pub(crate) fn checkbox(self, on: bool) -> &'static str {
        if on { self.checked } else { self.unchecked }
    }

    #[must_use]
    pub(crate) fn radio(self, on: bool) -> &'static str {
        if on { self.chosen } else { self.unchosen }
    }
}
