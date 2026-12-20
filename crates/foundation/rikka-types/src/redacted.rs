use std::fmt;

/// Stands in for a secret in `Debug` output.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Redacted;

impl Redacted {
    /// Shows whether an optional secret is present without showing it.
    #[must_use]
    pub fn option<T>(secret: Option<&T>) -> Option<Redacted> {
        secret.map(|_| Redacted)
    }
}

impl fmt::Debug for Redacted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}
