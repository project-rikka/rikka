use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rikka_renderer::TextureId;
use rikka_types::Size;

use rikka_picture::{ComputedImage, Feed, ImportedBuffer, VideoController};

/// An encoded picture, in a file or in memory.
#[derive(Clone, Debug)]
pub enum ImageDocument {
    Path(Arc<Path>),
    Bytes(Arc<[u8]>),
}

#[derive(Clone, Debug)]
pub struct Vector {
    document: ImageDocument,
    size: Option<(u32, u32)>,
}

impl Vector {
    #[must_use]
    pub fn new(document: ImageDocument) -> Vector {
        Vector {
            document,
            size: None,
        }
    }

    #[must_use]
    pub fn document(&self) -> &ImageDocument {
        &self.document
    }

    #[must_use]
    pub fn size(&self) -> Option<(u32, u32)> {
        self.size
    }

    fn rastered_for(self, size: Size) -> Vector {
        match self.size {
            Some(_) => self,
            None => Vector {
                size: Some(extents(size)),
                ..self
            },
        }
    }
}

impl ImageDocument {
    fn key(&self) -> DocumentKey {
        match self {
            ImageDocument::Path(path) => DocumentKey::Path(Arc::clone(path)),
            ImageDocument::Bytes(bytes) => DocumentKey::Bytes(BufferKey::from_buffer(bytes)),
        }
    }
}

/// A picture kept no larger than it is needed; see [`ImageSource::no_larger_than`].
#[derive(Clone, Debug)]
pub struct Reduced {
    document: ImageDocument,
    longest: u32,
}

impl Reduced {
    #[must_use]
    pub fn document(&self) -> &ImageDocument {
        &self.document
    }

    /// The most pixels the picture may keep along its longer side.
    #[must_use]
    pub fn longest(&self) -> u32 {
        self.longest
    }
}

/// A picture file at one state of its content; see [`ImageSource::file_at`].
#[derive(Clone, Debug)]
pub struct StampedFile {
    path: Arc<Path>,
    stamp: u64,
}

impl StampedFile {
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

const VECTOR_EXTENSIONS: [&str; 2] = ["svg", "svgz"];

const EXACT_UP_TO: u32 = 256;

const RASTER_STEP: u32 = 64;

const MAX_EXTENT: u32 = 16_384;

#[derive(Clone, Debug)]
pub enum ImageSource {
    Path(Arc<Path>),
    Stamped(StampedFile),
    Bytes(Arc<[u8]>),
    Reduced(Reduced),
    Vector(Vector),
    Rgba {
        width: u32,
        height: u32,
        pixels: Arc<[u8]>,
    },
    Feed(Feed),
    Computed(ComputedImage),
    Imported(ImportedBuffer),
    Texture {
        id: TextureId,
        size: Option<Size>,
    },
    Video(VideoController),
}

impl ImageSource {
    #[must_use]
    pub fn file(path: impl Into<Arc<Path>>) -> ImageSource {
        let path = path.into();
        let vector = path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                VECTOR_EXTENSIONS
                    .iter()
                    .any(|known| extension.eq_ignore_ascii_case(known))
            });
        match vector {
            true => ImageSource::Vector(Vector::new(ImageDocument::Path(path))),
            false => ImageSource::Path(path),
        }
    }

    /// A picture file that is decoded again whenever `stamp` differs, for files other programs
    /// rewrite in place; [`ImageSource::file`] keeps showing what it decoded first.
    #[must_use]
    pub fn file_at(path: impl Into<Arc<Path>>, stamp: u64) -> ImageSource {
        ImageSource::Stamped(StampedFile {
            path: path.into(),
            stamp,
        })
    }

    #[must_use]
    pub fn vector(document: impl Into<Arc<[u8]>>) -> ImageSource {
        ImageSource::Vector(Vector::new(ImageDocument::Bytes(document.into())))
    }

    /// Keeps a picture file at most `longest` pixels along its longer side once decoded, for
    /// pictures of any size shown small; other sources stay as they are.
    #[must_use]
    pub fn no_larger_than(self, longest: u32) -> ImageSource {
        let document = match self {
            ImageSource::Path(path) => ImageDocument::Path(path),
            ImageSource::Bytes(bytes) => ImageDocument::Bytes(bytes),
            settled => return settled,
        };
        ImageSource::Reduced(Reduced { document, longest })
    }

    #[must_use]
    pub fn rastered_for(self, size: Size) -> ImageSource {
        match self {
            ImageSource::Vector(vector) => ImageSource::Vector(vector.rastered_for(size)),
            settled => settled,
        }
    }

    pub(crate) fn is_still(&self) -> bool {
        match self {
            ImageSource::Path(_)
            | ImageSource::Stamped(_)
            | ImageSource::Bytes(_)
            | ImageSource::Reduced(_)
            | ImageSource::Vector(_)
            | ImageSource::Rgba { .. } => true,
            ImageSource::Feed(feed) => feed.is_still(),
            ImageSource::Computed(_)
            | ImageSource::Imported(_)
            | ImageSource::Texture { .. }
            | ImageSource::Video(_) => false,
        }
    }

    #[must_use]
    pub fn natural_size(&self) -> Option<Size> {
        match self {
            ImageSource::Path(_)
            | ImageSource::Stamped(_)
            | ImageSource::Bytes(_)
            | ImageSource::Reduced(_)
            | ImageSource::Vector(_) => None,
            ImageSource::Rgba { width, height, .. } => {
                Some(Size::new(*width as f32, *height as f32))
            }
            ImageSource::Feed(feed) => feed.size(),
            ImageSource::Computed(computed) => computed.size(),
            ImageSource::Imported(imported) => imported.size(),
            ImageSource::Texture { size, .. } => *size,
            ImageSource::Video(controller) => controller.size(),
        }
    }

    #[must_use]
    pub fn key(&self) -> SourceKey {
        match self {
            ImageSource::Path(path) => SourceKey::Path(Arc::clone(path)),
            ImageSource::Stamped(file) => SourceKey::Stamped {
                path: Arc::clone(&file.path),
                stamp: file.stamp,
            },
            ImageSource::Bytes(bytes) => SourceKey::Bytes(BufferKey::from_buffer(bytes)),
            ImageSource::Reduced(reduced) => SourceKey::Reduced {
                document: reduced.document.key(),
                longest: reduced.longest,
            },
            ImageSource::Rgba {
                width,
                height,
                pixels,
            } => SourceKey::Rgba {
                pixels: BufferKey::from_buffer(pixels),
                width: *width,
                height: *height,
            },
            ImageSource::Feed(feed) => SourceKey::Feed(feed.id()),
            ImageSource::Computed(computed) => SourceKey::Computed(computed.id()),
            ImageSource::Imported(imported) => SourceKey::Imported(imported.id()),
            ImageSource::Vector(vector) => SourceKey::Vector {
                document: vector.document.key(),
                size: vector.size,
            },
            ImageSource::Texture { id, .. } => SourceKey::Texture(*id),
            ImageSource::Video(controller) => SourceKey::Video(controller.id()),
        }
    }
}

fn extents(size: Size) -> (u32, u32) {
    let width = (size.width.ceil() as u32).clamp(1, MAX_EXTENT);
    let height = (size.height.ceil() as u32).clamp(1, MAX_EXTENT);
    let longest = width.max(height);
    let stepped = match longest <= EXACT_UP_TO {
        true => return (width, height),
        false => longest.div_ceil(RASTER_STEP) * RASTER_STEP,
    };
    let grown =
        |side: u32| (u64::from(side) * u64::from(stepped)).div_ceil(u64::from(longest)) as u32;
    (grown(width).max(1), grown(height).max(1))
}

impl PartialEq for ImageSource {
    fn eq(&self, other: &ImageSource) -> bool {
        self.key() == other.key()
    }
}

#[derive(Clone, Debug)]
pub struct BufferKey(Arc<[u8]>);

impl BufferKey {
    #[must_use]
    fn from_buffer(buffer: &Arc<[u8]>) -> BufferKey {
        BufferKey(Arc::clone(buffer))
    }

    fn is_sole_holder(&self) -> bool {
        Arc::strong_count(&self.0) == 1
    }
}

impl PartialEq for BufferKey {
    fn eq(&self, other: &BufferKey) -> bool {
        std::ptr::eq(Arc::as_ptr(&self.0), Arc::as_ptr(&other.0))
    }
}

impl Eq for BufferKey {}

impl Hash for BufferKey {
    fn hash<H: Hasher>(&self, hasher: &mut H) {
        self.0.as_ptr().addr().hash(hasher);
        self.0.len().hash(hasher);
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum DocumentKey {
    Path(Arc<Path>),
    Bytes(BufferKey),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SourceKey {
    Path(Arc<Path>),
    Stamped {
        path: Arc<Path>,
        stamp: u64,
    },
    Bytes(BufferKey),
    Reduced {
        document: DocumentKey,
        longest: u32,
    },
    Rgba {
        pixels: BufferKey,
        width: u32,
        height: u32,
    },
    Vector {
        document: DocumentKey,
        size: Option<(u32, u32)>,
    },
    Feed(u64),
    Computed(u64),
    Imported(u64),
    Texture(TextureId),
    Video(u64),
}

impl SourceKey {
    #[must_use]
    pub fn holds_buffer(&self) -> bool {
        self.buffer().is_some()
    }

    #[must_use]
    pub fn is_unreachable(&self) -> bool {
        self.buffer().is_some_and(BufferKey::is_sole_holder)
    }

    fn buffer(&self) -> Option<&BufferKey> {
        match self {
            SourceKey::Bytes(buffer)
            | SourceKey::Rgba { pixels: buffer, .. }
            | SourceKey::Reduced {
                document: DocumentKey::Bytes(buffer),
                ..
            }
            | SourceKey::Vector {
                document: DocumentKey::Bytes(buffer),
                ..
            } => Some(buffer),
            SourceKey::Path(_)
            | SourceKey::Stamped { .. }
            | SourceKey::Reduced {
                document: DocumentKey::Path(_),
                ..
            }
            | SourceKey::Vector {
                document: DocumentKey::Path(_),
                ..
            }
            | SourceKey::Feed(_)
            | SourceKey::Computed(_)
            | SourceKey::Imported(_)
            | SourceKey::Texture(_)
            | SourceKey::Video(_) => None,
        }
    }
}

impl From<&str> for ImageSource {
    fn from(path: &str) -> ImageSource {
        ImageSource::file(Arc::<Path>::from(Path::new(path)))
    }
}

impl From<String> for ImageSource {
    fn from(path: String) -> ImageSource {
        ImageSource::file(Arc::<Path>::from(PathBuf::from(path)))
    }
}

impl From<&Path> for ImageSource {
    fn from(path: &Path) -> ImageSource {
        ImageSource::file(Arc::<Path>::from(path))
    }
}

impl From<PathBuf> for ImageSource {
    fn from(path: PathBuf) -> ImageSource {
        ImageSource::file(Arc::<Path>::from(path))
    }
}

impl From<Arc<Path>> for ImageSource {
    fn from(path: Arc<Path>) -> ImageSource {
        ImageSource::file(path)
    }
}

impl From<Feed> for ImageSource {
    fn from(feed: Feed) -> ImageSource {
        ImageSource::Feed(feed)
    }
}

impl From<ComputedImage> for ImageSource {
    fn from(computed: ComputedImage) -> ImageSource {
        ImageSource::Computed(computed)
    }
}

impl From<Vec<u8>> for ImageSource {
    fn from(bytes: Vec<u8>) -> ImageSource {
        ImageSource::Bytes(Arc::from(bytes))
    }
}

impl From<Arc<[u8]>> for ImageSource {
    fn from(bytes: Arc<[u8]>) -> ImageSource {
        ImageSource::Bytes(bytes)
    }
}

impl From<&VideoController> for ImageSource {
    fn from(controller: &VideoController) -> ImageSource {
        ImageSource::Video(controller.clone())
    }
}

impl From<TextureId> for ImageSource {
    fn from(id: TextureId) -> ImageSource {
        ImageSource::Texture { id, size: None }
    }
}

impl From<(TextureId, Size)> for ImageSource {
    fn from((id, size): (TextureId, Size)) -> ImageSource {
        ImageSource::Texture {
            id,
            size: Some(size),
        }
    }
}
