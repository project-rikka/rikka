use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Upscaling {
    pub nvapi: bool,
    pub dlss_upgrade: bool,
    pub fsr4_upgrade: bool,
    pub xess_upgrade: bool,
}
