use serde::Deserialize;

use crate::contact::Contact;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ContactReply {
    #[serde(rename = "Contact", default)]
    pub contact: Option<Contact>,
}
