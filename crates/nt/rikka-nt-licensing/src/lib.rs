//! The store of software licenses that Windows programs share, in place of
//! `sppc.dll`.
//!
//! Vendors hand over the licenses of a product when they install it, and ask
//! for what these say when it starts. Here they are kept and read back, and no
//! more: nothing is activated, no product key is taken, and no product is ever
//! said to be licensed. A product of which the vendor allows it runs as one that
//! is not activated, and licenses itself with its vendor, as Microsoft 365 does
//! for the account one signs in with.

mod library;
mod license;
mod results;
mod store;

pub use library::licensing_library;
pub use license::{License, LicenseFile, Value};
pub use results::Refusal;
pub use store::{Kind, Standing, Store};
