mod connecting;

pub use connecting::{label, open};

pub static CATALOGS: &[(&str, &str)] = rikka_i18n::catalogs!();
