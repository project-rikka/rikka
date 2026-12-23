use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use rikka_types::{Color, Lens};

use crate::colors::ThemeColors;
use crate::editor::EditorColor;
use crate::error::{Error, Result};
use crate::overrides::{ColorKey, Overrides};
use crate::syntax::Token;
use crate::terminal::TerminalColor;
use crate::variant::Variant;

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct ThemeSpec {
    pub name: String,
    pub slug: String,
    pub variant: Variant,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default = "opaque")]
    pub opacity: f32,
    #[serde(default, deserialize_with = "crate::lens::table")]
    pub lens: Option<Lens>,
    #[serde(default)]
    pub frost: bool,
    pub colors: ThemeColors,
    #[serde(default)]
    pub terminal: Overrides<TerminalColor>,
    #[serde(default)]
    pub syntax: Overrides<Token>,
    #[serde(default)]
    pub editor: Overrides<EditorColor>,
}

const OPAQUE: f32 = 1.0;

fn opaque() -> f32 {
    OPAQUE
}

impl ThemeSpec {
    pub fn new(
        name: impl Into<String>,
        slug: impl Into<String>,
        variant: Variant,
        colors: ThemeColors,
    ) -> Result<Self> {
        let slug = slug.into();
        validate_slug(&slug)?;
        Ok(Self {
            name: name.into(),
            slug,
            variant,
            author: None,
            opacity: OPAQUE,
            lens: None,
            frost: false,
            colors,
            terminal: Overrides::new(),
            syntax: Overrides::new(),
            editor: Overrides::new(),
        })
    }

    pub fn from_toml_str(source: &str) -> Result<Self> {
        let spec: Self = toml::from_str(source)?;
        validate_slug(&spec.slug)?;
        if !(0.0..=1.0).contains(&spec.opacity) {
            return Err(Error::InvalidOpacity(spec.opacity));
        }
        if spec.lens.is_some() && spec.frost {
            return Err(Error::LensWithFrost);
        }
        Ok(spec)
    }

    pub fn from_path(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let source = fs::read_to_string(path).map_err(|source| Error::ReadFile {
            path: path.to_path_buf(),
            source,
        })?;
        Self::from_toml_str(&source)
    }

    #[must_use]
    pub fn to_toml(&self) -> String {
        let mut toml = String::new();
        field(&mut toml, "name", string(&self.name));
        field(&mut toml, "slug", string(&self.slug));
        field(&mut toml, "variant", string(self.variant.slug()));
        if let Some(author) = &self.author {
            field(&mut toml, "author", string(author));
        }
        if self.opacity != OPAQUE {
            field(&mut toml, "opacity", number(self.opacity));
        }
        if self.frost {
            field(&mut toml, "frost", toml::Value::Boolean(true));
        }
        if let Some(lens) = self.lens {
            table(&mut toml, "lens");
            for key in &crate::lens::KEYS {
                field(&mut toml, key.name, number((key.get)(lens)));
            }
        }
        table(&mut toml, "colors");
        for (role, color) in self.colors.declared() {
            field(&mut toml, role.slug(), hex(color));
        }
        colors(&mut toml, "terminal", &self.terminal);
        colors(&mut toml, "syntax", &self.syntax);
        colors(&mut toml, "editor", &self.editor);
        toml
    }
}

pub(crate) fn validate_slug(slug: &str) -> Result<()> {
    let valid = !slug.is_empty()
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
    match valid {
        true => Ok(()),
        false => Err(Error::InvalidSlug(slug.to_owned())),
    }
}

fn colors<K: ColorKey>(toml: &mut String, name: &str, overrides: &Overrides<K>) {
    if overrides.is_empty() {
        return;
    }
    table(toml, name);
    for key in K::ALL {
        if let Some(color) = overrides.get(*key) {
            field(toml, key.slug(), hex(color));
        }
    }
}

fn table(toml: &mut String, name: &str) {
    writeln!(toml, "\n[{name}]").expect("write to String");
}

fn field(toml: &mut String, key: &str, value: toml::Value) {
    writeln!(toml, "{key} = {value}").expect("write to String");
}

fn string(text: &str) -> toml::Value {
    toml::Value::String(text.to_owned())
}

fn hex(color: Color) -> toml::Value {
    toml::Value::String(color.to_hex())
}

fn number(value: f32) -> toml::Value {
    let shortest = value.to_string().parse().unwrap_or(f64::from(value));
    toml::Value::Float(shortest)
}
