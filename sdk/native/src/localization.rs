use std::rc::Rc;
use std::time::SystemTime;

use rikka_i18n::{Args, Catalog, I18n, I18nBuilder, Value};
use rikka_i18n_format::{
    ByteUnits, DateLength, DurationStyle, Formats, Fraction, ListKind, MessageFormatter,
};
use rikka_sync::Mutex;

use crate::abi::violation;
use crate::ffi;

const FALLBACK: &str = "en";

static CATALOGS: Mutex<Vec<Catalog>> = Mutex::new(Vec::new());

pub(crate) fn add_catalog(name: &str, text: &str) {
    let catalog = Catalog::parse(name, text)
        .unwrap_or_else(|error| violation(format!("invalid catalog {name}: {error}")));
    CATALOGS.lock().push(catalog);
    install();
}

pub(crate) fn add_catalog_folder(path: &str) {
    let report = rikka_i18n::load_dir(path);
    report.warn();
    CATALOGS.lock().extend(report.loaded);
    install();
}

pub(crate) fn builder() -> I18nBuilder {
    CATALOGS
        .lock()
        .iter()
        .cloned()
        .fold(I18n::builder(), I18nBuilder::catalog)
        .fallback(FALLBACK)
        .formatter(MessageFormatter)
}

fn install() {
    if let Err(error) = builder().install() {
        violation(format!("the catalogs disagree: {error}"));
    }
}

#[derive(Debug, Default)]
pub(crate) struct MessageArgs {
    entries: Vec<(String, Argument)>,
}

#[derive(Debug)]
enum Argument {
    Text(String),
    Int(i64),
    Float(f64),
}

impl MessageArgs {
    pub(crate) fn set_text(&mut self, name: &str, value: &str) {
        self.set(name, Argument::Text(value.to_owned()));
    }

    pub(crate) fn set_int(&mut self, name: &str, value: i64) {
        self.set(name, Argument::Int(value));
    }

    pub(crate) fn set_double(&mut self, name: &str, value: f64) {
        self.set(name, Argument::Float(value));
    }

    fn set(&mut self, name: &str, value: Argument) {
        match self.entries.iter_mut().find(|(known, _)| known == name) {
            Some(entry) => entry.1 = value,
            None => self.entries.push((name.to_owned(), value)),
        }
    }

    pub(crate) fn args(&self) -> Args<'_> {
        self.entries
            .iter()
            .fold(Args::new(), |args, (name, value)| match value {
                Argument::Text(text) => args.set(name, Value::Text(text)),
                Argument::Int(number) => args.set(name, Value::Int(*number)),
                Argument::Float(number) => args.set(name, Value::Float(*number)),
            })
    }
}

#[derive(Debug, Default)]
pub(crate) struct TextList {
    items: Vec<String>,
}

impl TextList {
    pub(crate) fn append(&mut self, item: &str) {
        self.items.push(item.to_owned());
    }

    pub(crate) fn format(&self, style: ffi::ListStyle) -> String {
        let kind = match style {
            ffi::ListStyle::Conjunction => ListKind::And,
            ffi::ListStyle::Disjunction => ListKind::Or,
            ffi::ListStyle::Unit => ListKind::Unit,
        };
        formats().list(&self.items, kind)
    }
}

pub(crate) fn formats() -> Rc<Formats> {
    let tag = rikka_i18n::current_locale().to_string();
    Formats::shared(&tag)
        .or_else(|error| {
            tracing::warn!("formatting in the root locale: {error}");
            Formats::shared("und")
        })
        .unwrap_or_else(|error| violation(format!("no formatting data: {error}")))
}

pub(crate) fn fraction(minimum: u32, maximum: u32) -> Fraction {
    u8::try_from(minimum)
        .ok()
        .zip(u8::try_from(maximum).ok())
        .and_then(|(minimum, maximum)| Fraction::new(minimum, maximum))
        .unwrap_or_else(|| {
            violation(format!(
                "{minimum} to {maximum} fraction digits is not a range within 0 to 20"
            ))
        })
}

pub(crate) fn moment(millis: i64) -> SystemTime {
    rikka_i18n_format::from_unix_millis(millis)
        .unwrap_or_else(|| violation(format!("{millis} ms is not a representable moment")))
}

pub(crate) fn date_length(length: ffi::DateLength) -> DateLength {
    match length {
        ffi::DateLength::Short => DateLength::Short,
        ffi::DateLength::Medium => DateLength::Medium,
        ffi::DateLength::Long => DateLength::Long,
        ffi::DateLength::Full => DateLength::Full,
    }
}

pub(crate) fn byte_units(units: ffi::ByteUnits) -> ByteUnits {
    match units {
        ffi::ByteUnits::Decimal => ByteUnits::Decimal,
        ffi::ByteUnits::Binary => ByteUnits::Binary,
    }
}

pub(crate) fn duration_style(style: ffi::DurationStyle) -> DurationStyle {
    match style {
        ffi::DurationStyle::Long => DurationStyle::Long,
        ffi::DurationStyle::Short => DurationStyle::Short,
        ffi::DurationStyle::Narrow => DurationStyle::Narrow,
        ffi::DurationStyle::Digital => DurationStyle::Digital,
    }
}
