//! Side-by-side assemblies: which versions of shared libraries a program asks
//! for in its manifest, and the activation context that tells `ntdll.dll`.

mod builder;
mod configuration;
mod context;
mod error;
mod identity;
mod index;
mod manifest;
mod store;

pub use configuration::probed_folders;
pub use context::{Program, activation_context};
pub use error::{Error, Result};
pub use identity::{Identity, Version};
pub use manifest::{File, Manifest, RuntimeClass, Tested, Threading, WindowClass};
pub use store::{Assembly, Store};
