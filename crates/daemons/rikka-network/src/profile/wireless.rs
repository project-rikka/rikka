use std::fmt;

use rikka_types::Redacted;

use crate::access_point::ApMode;
use crate::security::Security;
use crate::ssid::Ssid;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WirelessProfile {
    pub ssid: Ssid,
    pub hidden: bool,
    pub mode: ApMode,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct SecurityProfile {
    pub security: Security,
    pub passphrase: Option<String>,
}

impl fmt::Debug for SecurityProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SecurityProfile")
            .field("security", &self.security)
            .field("passphrase", &Redacted::option(self.passphrase.as_ref()))
            .finish()
    }
}
