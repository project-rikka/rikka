mod address;
pub mod endpoint;
mod error;
mod model;
pub mod parse;

pub use address::{Address, ORIGIN};
pub use endpoint::Reading;
pub use error::{Error, Result};
pub use model::{
    Article, Comment, Creator, File, Image, Neighbour, Notice, Person, Piece, Plan, Post, PostId,
};
pub use parse::{Cursor, Found, Page};
