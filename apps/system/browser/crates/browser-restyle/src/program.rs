use std::sync::{Arc, LazyLock};

use rikka_theme::Theme;
use rikka_types::Color;
use rikka_web::Restyler;
use serde::Serialize;

const PROGRAM: &str = concat!(
    "(() => {\n\"use strict\";\n",
    include_str!("../scripts/color.js"),
    include_str!("../scripts/palette.js"),
    include_str!("../scripts/values.js"),
    include_str!("../scripts/sheets.js"),
    include_str!("../scripts/images.js"),
    include_str!("../scripts/elements.js"),
    include_str!("../scripts/main.js"),
    "\nreturn start;\n})()\n",
);

static SOURCE: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from(PROGRAM));

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Options<'a> {
    dark: bool,
    background: String,
    surface: String,
    surface_variant: String,
    outline: String,
    text_muted: String,
    text: String,
    accent: String,
    hues: Hues,
    exceptions: &'a [String],
}

#[derive(Serialize)]
struct Hues {
    red: String,
    green: String,
    yellow: String,
    blue: String,
    magenta: String,
    cyan: String,
}

fn hex(color: Color) -> String {
    color.with_alpha(1.0).to_hex()
}

pub fn restyler(theme: &Theme, exceptions: &[String]) -> serde_json::Result<Restyler> {
    let palette = theme.opaque_palette();
    let ansi = theme.ansi();
    let options = Options {
        dark: theme.is_dark(),
        background: hex(palette.background),
        surface: hex(palette.surface),
        surface_variant: hex(palette.surface_variant),
        outline: hex(palette.outline),
        text_muted: hex(palette.text_muted),
        text: hex(palette.text),
        accent: hex(palette.accent),
        hues: Hues {
            red: hex(ansi.red()),
            green: hex(ansi.green()),
            yellow: hex(ansi.yellow()),
            blue: hex(ansi.blue()),
            magenta: hex(ansi.magenta()),
            cyan: hex(ansi.cyan()),
        },
        exceptions,
    };
    Restyler::new(Arc::clone(&SOURCE)).with_options(&options)
}
