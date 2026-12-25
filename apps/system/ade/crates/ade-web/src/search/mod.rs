mod brave;
mod key;
mod query;

pub(crate) use brave::Brave;
pub use key::SearchKey;
pub use query::{Freshness, Query};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub title: String,
    pub address: String,
    pub published: Option<String>,
    pub excerpt: String,
}
