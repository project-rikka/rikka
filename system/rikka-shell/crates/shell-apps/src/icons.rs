use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use futures_util::Stream;
use rikka_icons::Icons;
use rikka_image::ColorScheme;
use rikka_ui::{IconSource, ImageSource};

use crate::footprints::Footprints;
use crate::indexing::Indexer;
use crate::symbols::for_categories;
use crate::{DesktopEntry, Installed};

const LOOKUP_SIZE: u32 = 48;

const SYMBOLIC: &str = "-symbolic";

#[derive(Clone, Debug)]
pub struct AppIcons(Rc<RefCell<State>>);

impl AppIcons {
    #[must_use]
    pub(crate) fn read(theme: &str, installed: Installed, scheme: ColorScheme) -> AppIcons {
        let mut state = State {
            icons: None,
            indexer: Indexer::start(),
            target_theme: theme.to_owned(),
            scan: installed.scan(),
            installed,
            shipped: HashMap::new(),
            footprints: Footprints::start(scheme),
        };
        state.settle();
        AppIcons(Rc::new(RefCell::new(state)))
    }

    pub(crate) fn wear(&self, theme: String) {
        let mut state = self.0.borrow_mut();
        state.target_theme = theme;
        state.settle();
    }

    pub(crate) fn follow_scheme(&self, scheme: ColorScheme) {
        self.0.borrow_mut().footprints.wear(scheme);
    }

    #[must_use]
    pub fn shipped(&self, root: &Path, name: &str) -> Option<IconSource> {
        let mut state = self.0.borrow_mut();
        state.settle();
        state
            .shipped
            .entry(root.to_path_buf())
            .or_insert_with(|| Icons::with_root(root))
            .lookup(name, LOOKUP_SIZE, 1)
            .map(drawn)
    }

    #[must_use]
    pub fn named(&self, name: &str) -> Option<IconSource> {
        let mut state = self.0.borrow_mut();
        state.settle();
        state.lookup(name).map(drawn)
    }

    #[must_use]
    pub fn icon_for(&self, entry: Option<&DesktopEntry>) -> IconSource {
        let mut state = self.0.borrow_mut();
        state.settle();

        let themed_icon = entry
            .and_then(|entry| entry.icon.as_deref())
            .and_then(|name| state.lookup(name));
        match themed_icon {
            Some(path) => drawn(path),
            None => {
                let categories = entry.map_or(&[][..], |entry| entry.categories.as_slice());
                IconSource::from(for_categories(categories))
            }
        }
    }

    #[must_use]
    pub fn for_app(&self, entry: Option<&DesktopEntry>, app_id: &str) -> IconSource {
        match entry {
            Some(entry) => self.icon_for(Some(entry)),
            None => self.named(app_id).unwrap_or_else(|| self.icon_for(None)),
        }
    }

    pub fn measured(&self) -> impl Stream<Item = ()> + Send + 'static + use<> {
        self.0.borrow().footprints.changes()
    }

    pub fn indexed(&self) -> impl Stream<Item = ()> + Send + 'static + use<> {
        self.0.borrow().indexer.changes()
    }

    #[must_use]
    pub fn footprint(&self, icon: &IconSource) -> f32 {
        match icon {
            IconSource::Picture(picture) => self.0.borrow_mut().footprints.scale(picture),
            IconSource::Glyph(_) | IconSource::Mask(_) => 1.0,
        }
    }
}

#[derive(Debug)]
pub(crate) struct State {
    icons: Option<Arc<Icons>>,
    indexer: Indexer,
    target_theme: String,
    installed: Installed,
    scan: u64,
    shipped: HashMap<PathBuf, Icons>,
    footprints: Footprints,
}

impl State {
    fn settle(&mut self) {
        let scan = self.installed.scan();
        if self.scan != scan {
            self.scan = scan;
            self.shipped.clear();
            self.footprints.forget();
        }
        if let Some(icons) = self.indexer.take() {
            self.icons = Some(icons);
        }
        self.indexer
            .want(&self.target_theme, scan, self.icons.as_ref());
    }

    fn lookup(&self, name: &str) -> Option<Arc<Path>> {
        self.icons.as_ref()?.lookup(name, LOOKUP_SIZE, 1)
    }
}

fn drawn(path: Arc<Path>) -> IconSource {
    let symbolic = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| stem.ends_with(SYMBOLIC));
    match symbolic {
        true => IconSource::Mask(ImageSource::file(path)),
        false => IconSource::from(path),
    }
}
