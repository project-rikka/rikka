mod resolver;
mod source;

pub use resolver::{DirectResolver, TextureResolver};
pub use source::{
    BufferKey, DocumentKey, ImageDocument, ImageSource, Reduced, SourceKey, StampedFile, Vector,
};
