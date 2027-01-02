//! Tells who signed a driver or program of Windows and that nobody changed it
//! since.
//!
//! A file carries its signature itself or is listed in a catalog, a signed list
//! of the digests of files. Either way the certificates have to lead to a root
//! of Microsoft and the signer has to be one that may sign files of its kind.

mod certificate;
mod digests;
mod element;
mod error;
mod message;
mod roots;
mod signer;

pub use digests::Digests;
pub use error::{Error, Result};
pub use roots::Roots;
pub use signer::{Signer, SigningLevel};

use message::{Message, kind};

/// Checks the signatures a file carries and returns who signed it.
///
/// # Errors
///
/// Fails when the file carries no signature, or none that `roots` vouch for and
/// that is for this file.
pub fn check_carried(digests: &Digests<'_>, roots: &Roots) -> Result<Signer> {
    let mut failure = Error::NotSigned;
    let mut waiting = digests.signatures();
    while let Some(bytes) = waiting.pop() {
        match Message::parse(bytes) {
            Ok(message) => {
                match message
                    .confirm(kind::OF_FILE, |content| digests.are_told_by(content))
                    .and_then(|()| message.signer(roots))
                {
                    Ok(signer) => return Ok(signer),
                    Err(error) => failure = error,
                }
                waiting.extend(message.nested());
            }
            Err(error) => failure = error,
        }
    }
    Err(failure)
}

/// Checks a file against a catalog and returns who signed the catalog.
///
/// # Errors
///
/// Fails when the catalog does not list the file or `roots` do not vouch for
/// its own signature.
pub fn check_listed(digests: &Digests<'_>, catalog: &[u8], roots: &Roots) -> Result<Signer> {
    if !digests.are_in(catalog) {
        return Err(Error::NotSigned);
    }
    let message = Message::parse(catalog)?;
    message.confirm(kind::CATALOG, |content| {
        if digests.are_listed_in(content) {
            Ok(())
        } else {
            Err(Error::NotSigned)
        }
    })?;
    message.signer(roots)
}
