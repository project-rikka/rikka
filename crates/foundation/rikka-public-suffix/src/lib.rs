mod domain;
mod rules {
    include!(concat!(env!("OUT_DIR"), "/rules.rs"));
}
mod suffix;
mod table;

pub use domain::{is_public_suffix, registrable_domain, site};
pub use suffix::{Section, Suffix, icann_suffix, suffix};
