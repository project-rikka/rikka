use std::cell::OnceCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rikka_fs::normalized;
use rikka_markdown::{markdown, markdown_text};
use rikka_ui::search::{Hits, Search, Tally};
use rikka_ui::{Element, Inset, IntoHandler, Styled, View};
use rikka_widgets::{container, scrollable};

/// A Markdown document rendered as a page that can be searched.
#[derive(Debug)]
pub struct Prose {
    source: Arc<str>,
    plain: OnceCell<Arc<str>>,
    hits: Hits,
}

impl Prose {
    #[must_use]
    pub fn new(source: impl Into<Arc<str>>) -> Prose {
        Prose {
            source: source.into(),
            plain: OnceCell::new(),
            hits: Hits::default(),
        }
    }

    /// Follows what `search` asks for now and reports the tally back to it.
    pub fn refresh(&mut self, search: &Search) {
        let query = search.query();
        if !search.is_open() || !query.is_readable() {
            self.hits.forget();
            search.report(Tally::default());
            return;
        }
        let plain = self.plain.get_or_init(|| markdown_text(&self.source));
        self.hits.refresh(&query, plain);
        self.hits.follow(search.take_step());
        search.report(self.hits.tally());
    }

    /// The page, with pictures and links read relative to the folder of `path`.
    pub fn view<Marker>(
        &self,
        path: &Path,
        search: &Search,
        on_link: impl IntoHandler<(String,), (), Marker>,
    ) -> Element {
        scrollable(
            container(
                markdown(Arc::clone(&self.source))
                    .on_link(on_link)
                    .found(search.found().current(self.hits.current()))
                    .base(folder_of(path))
                    .fill_width(),
            )
            .padding(Inset::xy(16.0, 20.0)),
        )
        .grow(1.0)
        .build()
    }
}

/// The local file a link on the page at `page` names, or `None` for addresses of other places.
#[must_use]
pub fn linked_file(page: &Path, target: &str) -> Option<PathBuf> {
    let target = target.split(['#', '?']).next().unwrap_or(target);
    if target.is_empty() {
        return None;
    }
    if let Some((scheme, _)) = target.split_once("://") {
        return match scheme.eq_ignore_ascii_case("file") {
            true => rikka_open::uri_to_path(target),
            false => None,
        };
    }
    Some(normalized(
        &folder_of(page).join(rikka_open::decode_path(target)),
    ))
}

fn folder_of(page: &Path) -> &Path {
    page.parent().unwrap_or(Path::new("."))
}
