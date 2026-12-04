use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Certificate {
    der: Vec<u8>,
}

impl Certificate {
    pub fn from_der(der: impl Into<Vec<u8>>) -> Result<Certificate> {
        let der = der.into();
        reqwest::Certificate::from_der(&der).map_err(|error| Error::Tls(Box::new(error)))?;
        Ok(Certificate { der })
    }

    #[must_use]
    pub fn as_der(&self) -> &[u8] {
        &self.der
    }

    pub(crate) fn to_reqwest(&self) -> Result<reqwest::Certificate> {
        reqwest::Certificate::from_der(&self.der).map_err(|error| Error::Tls(Box::new(error)))
    }
}
