mod address;
mod error;
mod feed;
mod ids;
mod model;
mod novel_text;
pub mod oauth;
mod page;
pub mod parse;
mod request;
mod work;

pub use address::Address;
pub use error::{Error, Result};
pub use feed::{Entry, Head, Listing, Source};
pub use ids::{CommentId, IllustId, NotificationId, NovelId, SeriesId, UserId};
pub use model::{
    AiType, BookmarkDetail, BookmarkTag, BookmarkTagState, Comment, Illust, IllustKind,
    IllustSeries, Notification, Novel, NovelSeries, Pictures, Profile, Rating, SeriesRef, Stamp,
    Tag, TrendTag, Ugoira, UgoiraFrame, UgoiraQuality, User, UserPreview, Visibility,
};
pub use novel_text::{Block, Inline, Neighbour, NovelPage, NovelText, Picture};
pub use page::{Cursor, Page};
pub use parse::Me;
pub use request::{Method, Request, Speech, Subject};
pub use work::{Chart, Matching, Search, Sort, Span, Work};
