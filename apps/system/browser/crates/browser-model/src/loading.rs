use std::collections::{HashMap, HashSet};

use crate::Favicon;
use browser_store::{Store, WindowState};

use crate::ids::SpaceId;

#[derive(Debug, Default)]
pub struct Loaded {
    pub profiles: Vec<browser_store::Profile>,
    pub spaces: Vec<browser_store::Space>,
    pub favorites: Vec<browser_store::Favorite>,
    pub pinned: HashMap<SpaceId, Vec<browser_store::PinnedNode>>,
    pub last_window: Option<WindowState>,
    pub favicons: HashMap<String, Favicon>,
}

impl Loaded {
    pub fn read(store: &Store) -> browser_store::Result<Loaded> {
        let profiles = store.profiles()?;
        let spaces = store.spaces()?;
        let mut favorites = Vec::new();
        for profile in &profiles {
            favorites.extend(store.favorites(profile.id)?);
        }
        let mut pinned = HashMap::new();
        for space in &spaces {
            pinned.insert(space.id, store.pinned(space.id)?);
        }
        let last_window = store.last_window()?;
        let mut loaded = Loaded {
            profiles,
            spaces,
            favorites,
            pinned,
            last_window,
            favicons: HashMap::new(),
        };
        for url in loaded.urls() {
            match store.favicon_for_url(&url) {
                Ok(Some(image)) => {
                    let favicon = Favicon {
                        width: image.width,
                        height: image.height,
                        rgba: image.rgba,
                        svg: None,
                    };
                    loaded.favicons.insert(url, favicon);
                }
                Ok(None) => {}
                Err(error) => tracing::warn!(%error, "failed to read favicon"),
            }
        }
        Ok(loaded)
    }

    fn urls(&self) -> HashSet<String> {
        let mut urls: HashSet<String> = self
            .favorites
            .iter()
            .map(|favorite| favorite.url.clone())
            .collect();
        let mut stack: Vec<&browser_store::PinnedNode> = self.pinned.values().flatten().collect();
        while let Some(node) = stack.pop() {
            match node {
                browser_store::PinnedNode::Folder { children, .. } => stack.extend(children),
                browser_store::PinnedNode::Tab(tab) => {
                    urls.insert(tab.url.clone());
                }
            }
        }
        urls
    }

    pub fn favicon(&self, url: &str) -> Option<Favicon> {
        self.favicons.get(url).cloned()
    }
}
