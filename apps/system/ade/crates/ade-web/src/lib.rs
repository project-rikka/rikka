mod error;
mod read;
mod recent;
mod search;
mod web;

pub use error::{Error, Result};
pub use read::{Content, Heading, Outline, Page, Room, Shown};
pub use search::{Found, Freshness, Query, SearchKey};
pub use web::{Web, WebBuilder};
