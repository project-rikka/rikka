use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Arc;

use fanbox_api::{
    Article, Comment, Creator, Cursor, Found, Notice, Page, Plan, Post, PostId, Result,
};
use fanbox_client::Feed;
use rikka_app::prelude::*;
use social_surface::Shelf;

const KEPT_DETAILS: usize = 64;

pub(crate) struct Posts {
    pub(crate) items: Vec<Arc<Post>>,
    pub(crate) next: Option<Cursor>,
    pub(crate) loading: bool,
    pub(crate) error: Option<String>,
    pub(crate) place: Place,
}

pub(crate) struct Thread {
    pub(crate) comments: Vec<Comment>,
    pub(crate) next: Option<Cursor>,
    pub(crate) loading: bool,
    pub(crate) error: Option<String>,
}

#[derive(State)]
pub(crate) struct Feeds {
    #[untracked]
    posts: HashMap<Feed, Posts>,
    #[untracked]
    threads: HashMap<PostId, Thread>,
    #[untracked]
    pub(crate) articles: Shelf<PostId, Arc<Article>>,
    #[untracked]
    pub(crate) creators: Shelf<String, Arc<Creator>>,
    #[untracked]
    pub(crate) plans: Shelf<String, Arc<[Plan]>>,
    #[untracked]
    pub(crate) followed: Shelf<(), Arc<[Creator]>>,
    #[untracked]
    pub(crate) supported: Shelf<(), Arc<[Plan]>>,
    #[untracked]
    pub(crate) recommended: Shelf<(), Arc<[Creator]>>,
    #[untracked]
    pub(crate) found: Shelf<String, Arc<Found>>,
    #[untracked]
    pub(crate) notices: Shelf<(), Page<Notice>>,
    catalog: Revision,
}

impl Feeds {
    pub(crate) fn new() -> Feeds {
        Feeds {
            posts: HashMap::new(),
            threads: HashMap::new(),
            articles: Shelf::new(KEPT_DETAILS),
            creators: Shelf::new(KEPT_DETAILS),
            plans: Shelf::new(KEPT_DETAILS),
            followed: Shelf::new(KEPT_DETAILS),
            supported: Shelf::new(KEPT_DETAILS),
            recommended: Shelf::new(KEPT_DETAILS),
            found: Shelf::new(KEPT_DETAILS),
            notices: Shelf::new(KEPT_DETAILS),
            catalog: Revision::new(),
        }
    }

    pub(crate) fn seen(&self) -> &Feeds {
        self.catalog.read();
        self
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.posts.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        self.posts.clear();
        self.threads.clear();
        self.articles.clear();
        self.creators.clear();
        self.plans.clear();
        self.followed.clear();
        self.supported.clear();
        self.recommended.clear();
        self.found.clear();
        self.notices.clear();
        self.catalog.changed();
    }

    pub(crate) fn posts(&self, feed: &Feed) -> Option<&Posts> {
        self.catalog.read();
        self.posts.get(feed)
    }

    pub(crate) fn find_post(&self, id: &PostId) -> Option<Arc<Post>> {
        self.catalog.read();
        self.posts
            .values()
            .find_map(|posts| posts.items.iter().find(|post| &post.id == id).cloned())
    }

    pub(crate) fn begin_posts(&mut self, feed: &Feed, more: bool) -> Option<Option<Cursor>> {
        let posts = self.posts.entry(feed.clone()).or_insert_with(|| Posts {
            items: Vec::new(),
            next: None,
            loading: false,
            error: None,
            place: Place::new(),
        });
        let fresh = posts.items.is_empty() && posts.next.is_none() && posts.error.is_none();
        let wanted = !posts.loading && (fresh && !more || more && posts.next.is_some());
        if !wanted {
            return None;
        }
        posts.loading = true;
        posts.error = None;
        self.catalog.changed();
        Some(if more { posts.next.clone() } else { None })
    }

    pub(crate) fn posts_landed(&mut self, feed: &Feed, more: bool, result: Result<Page<Post>>) {
        let Some(posts) = self.posts.get_mut(feed) else {
            return;
        };
        posts.loading = false;
        match result {
            Ok(page) => {
                let fresh: Vec<Arc<Post>> = page.items.into_iter().map(Arc::new).collect();
                match more {
                    true => {
                        let fresh: Vec<Arc<Post>> = fresh
                            .into_iter()
                            .filter(|post| !posts.items.iter().any(|known| known.id == post.id))
                            .collect();
                        posts.items.extend(fresh);
                    }
                    false => posts.items = fresh,
                }
                posts.next = page.next;
            }
            Err(error) => posts.error = Some(error.to_string()),
        }
        self.catalog.changed();
    }

    pub(crate) fn invalidate(&mut self, feed: &Feed) {
        self.posts.remove(feed);
        self.catalog.changed();
    }

    pub(crate) fn thread(&self, post: &PostId) -> Option<&Thread> {
        self.catalog.read();
        self.threads.get(post)
    }

    pub(crate) fn begin_thread(&mut self, post: &PostId, more: bool) -> Option<Option<Cursor>> {
        let thread = self.threads.entry(post.clone()).or_insert_with(|| Thread {
            comments: Vec::new(),
            next: None,
            loading: false,
            error: None,
        });
        let fresh = thread.comments.is_empty() && thread.next.is_none();
        let wanted = !thread.loading && (fresh && !more || more && thread.next.is_some());
        if !wanted {
            return None;
        }
        thread.loading = true;
        thread.error = None;
        self.catalog.changed();
        Some(if more { thread.next.clone() } else { None })
    }

    pub(crate) fn thread_landed(
        &mut self,
        post: &PostId,
        more: bool,
        result: Result<Page<Comment>>,
    ) {
        let Some(thread) = self.threads.get_mut(post) else {
            return;
        };
        thread.loading = false;
        match result {
            Ok(page) => {
                match more {
                    true => thread.comments.extend(page.items),
                    false => thread.comments = page.items,
                }
                thread.next = page.next;
            }
            Err(error) => thread.error = Some(error.to_string()),
        }
        self.catalog.changed();
    }

    pub(crate) fn forget_thread(&mut self, post: &PostId) {
        self.threads.remove(post);
        self.catalog.changed();
    }

    pub(crate) fn begin_detail<K: Clone + Eq + Hash, V>(
        &mut self,
        pick: fn(&mut Feeds) -> &mut Shelf<K, V>,
        key: &K,
    ) -> bool {
        let started = pick(self).begin(key);
        if started {
            self.catalog.changed();
        }
        started
    }

    pub(crate) fn land_detail<K: Clone + Eq + Hash, V>(
        &mut self,
        pick: fn(&mut Feeds) -> &mut Shelf<K, V>,
        key: &K,
        result: Result<V>,
    ) {
        pick(self).land(key, result);
        self.catalog.changed();
    }

    pub(crate) fn forget_detail<K: Clone + Eq + Hash, V>(
        &mut self,
        pick: fn(&mut Feeds) -> &mut Shelf<K, V>,
        key: &K,
    ) {
        pick(self).forget(key);
        self.catalog.changed();
    }

    pub(crate) fn patch_like(&mut self, id: &PostId) {
        for posts in self.posts.values_mut() {
            for post in &mut posts.items {
                if &post.id == id {
                    *post = Arc::new(post.with_like());
                }
            }
        }
        for article in self.articles.values_mut() {
            if &article.post.id == id {
                let mut liked = (**article).clone();
                liked.post = liked.post.with_like();
                *article = Arc::new(liked);
            }
        }
        self.catalog.changed();
    }

    pub(crate) fn patch_follow(&mut self, user: &str, followed: bool) {
        for creator in self.creators.values_mut() {
            if creator.user.id == user {
                let mut changed = (**creator).clone();
                changed.followed = followed;
                *creator = Arc::new(changed);
            }
        }
        self.catalog.changed();
    }
}

impl std::fmt::Debug for Feeds {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Feeds")
            .field("posts", &self.posts.len())
            .finish_non_exhaustive()
    }
}
