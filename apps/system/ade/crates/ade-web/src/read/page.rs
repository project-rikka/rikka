use std::path::PathBuf;

use super::shown::Shown;

const LONGEST_BRIEF: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    /// Where the page was finally found.
    pub address: String,
    /// The address asked for, when it led somewhere else.
    pub redirected_from: Option<String>,
    pub title: Option<String>,
    pub published: Option<String>,
    /// The page as it was served.
    pub original: PathBuf,
    pub content: Content,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Text {
        path: PathBuf,
        shown: Shown,
        /// How many pages the document has, each beginning with a `--- page N ---` line. A document
        /// whose text was cut off has none.
        pages: Option<usize>,
    },
    /// A page drawn by scripts, which holds next to no text of its own.
    Scripted {
        text: String,
    },
    /// A PDF without a text layer, whose pages `renderer` turns into pictures.
    Scanned {
        pages: usize,
        renderer: PathBuf,
    },
    Picture,
    Other {
        media: String,
        bytes: usize,
    },
}

pub(super) fn brief(line: &str) -> String {
    rikka_format::truncate(line, LONGEST_BRIEF).into_owned()
}
