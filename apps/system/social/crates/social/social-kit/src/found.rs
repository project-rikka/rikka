use crate::Address;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub service: &'static str,
    pub title: String,
    pub detail: String,
    pub picture: Option<String>,
    pub address: Address,
}
