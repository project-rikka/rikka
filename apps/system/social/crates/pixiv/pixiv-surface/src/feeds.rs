use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Arc;

use pixiv_api::{
    BookmarkTag, Comment, CommentId, Cursor, Entry, Head, Illust, IllustId, Listing, Novel,
    NovelId, NovelText, Page, Profile, Result, Source, Subject, TrendTag, UserId, Work,
};
use pixiv_client::Animation;
use rikka_app::prelude::*;
use social_surface::{Loadable, Shelf};

const KEPT_LISTINGS: usize = 32;
const KEPT_DETAILS: usize = 64;
const KEPT_ANIMATIONS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Loading {
    Idle,
    First,
    More,
}

pub(crate) struct Feed {
    pub(crate) entries: Vec<Entry>,
    pub(crate) ranking: Vec<Entry>,
    pub(crate) head: Option<Head>,
    pub(crate) next: Option<Cursor>,
    pub(crate) loading: Loading,
    pub(crate) error: Option<String>,
    pub(crate) place: Place,
    revision: Revision,
    used: u64,
}

impl Feed {
    fn new() -> Feed {
        Feed {
            entries: Vec::new(),
            ranking: Vec::new(),
            head: None,
            next: None,
            loading: Loading::First,
            error: None,
            place: Place::new(),
            revision: Revision::new(),
            used: 0,
        }
    }

    pub(crate) fn is_exhausted(&self) -> bool {
        self.next.is_none() && self.loading == Loading::Idle
    }
}

pub(crate) struct Thread {
    pub(crate) comments: Vec<Comment>,
    pub(crate) next: Option<Cursor>,
    pub(crate) loading: bool,
    pub(crate) error: Option<String>,
    pub(crate) replies: HashMap<CommentId, Loadable<Vec<Comment>>>,
}

#[derive(State)]
pub(crate) struct Feeds {
    #[untracked]
    feeds: HashMap<Source, Feed>,
    #[untracked]
    pub(crate) illusts: Shelf<IllustId, Arc<Illust>>,
    #[untracked]
    pub(crate) novels: Shelf<NovelId, Arc<Novel>>,
    #[untracked]
    pub(crate) texts: Shelf<NovelId, Arc<NovelText>>,
    #[untracked]
    pub(crate) profiles: Shelf<UserId, Arc<Profile>>,
    #[untracked]
    pub(crate) animations: Shelf<IllustId, Arc<Animation>>,
    #[untracked]
    pub(crate) trends: Shelf<Work, Arc<[TrendTag]>>,
    #[untracked]
    pub(crate) bookmark_tags: Shelf<(Work, pixiv_api::Visibility), Arc<[BookmarkTag]>>,
    #[untracked]
    pub(crate) notices: Shelf<(), Page<pixiv_api::Notification>>,
    #[untracked]
    threads: HashMap<Subject, Thread>,
    catalog: Revision,
    #[untracked]
    clock: u64,
}

impl Feeds {
    pub(crate) fn new() -> Feeds {
        Feeds {
            feeds: HashMap::new(),
            illusts: Shelf::new(KEPT_DETAILS),
            novels: Shelf::new(KEPT_DETAILS),
            texts: Shelf::new(KEPT_DETAILS),
            profiles: Shelf::new(KEPT_DETAILS),
            animations: Shelf::new(KEPT_ANIMATIONS),
            trends: Shelf::new(KEPT_DETAILS),
            bookmark_tags: Shelf::new(KEPT_DETAILS),
            notices: Shelf::new(KEPT_DETAILS),
            threads: HashMap::new(),
            catalog: Revision::new(),
            clock: 0,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.feeds.is_empty()
    }

    pub(crate) fn seen(&self) -> &Feeds {
        self.catalog.read();
        self
    }

    pub(crate) fn find_illust(&self, id: IllustId) -> Option<Arc<Illust>> {
        self.catalog.read();
        self.illusts.ready(&id).cloned().or_else(|| {
            self.feeds.values().find_map(|feed| {
                feed.entries
                    .iter()
                    .chain(&feed.ranking)
                    .find_map(|entry| match entry {
                        Entry::Illust(illust) if illust.id == id => Some(Arc::clone(illust)),
                        _ => None,
                    })
            })
        })
    }

    pub(crate) fn find_novel(&self, id: NovelId) -> Option<Arc<Novel>> {
        self.catalog.read();
        self.novels.ready(&id).cloned().or_else(|| {
            self.feeds.values().find_map(|feed| {
                feed.entries
                    .iter()
                    .chain(&feed.ranking)
                    .find_map(|entry| match entry {
                        Entry::Novel(novel) if novel.id == id => Some(Arc::clone(novel)),
                        _ => None,
                    })
            })
        })
    }

    pub(crate) fn feed(&self, source: &Source) -> Option<&Feed> {
        self.catalog.read();
        let feed = self.feeds.get(source)?;
        feed.revision.read();
        Some(feed)
    }

    pub(crate) fn thread(&self, subject: &Subject) -> Option<&Thread> {
        self.catalog.read();
        self.threads.get(subject)
    }

    pub(crate) fn clear(&mut self) {
        self.feeds.clear();
        self.illusts.clear();
        self.novels.clear();
        self.texts.clear();
        self.profiles.clear();
        self.animations.clear();
        self.trends.clear();
        self.bookmark_tags.clear();
        self.notices.clear();
        self.threads.clear();
        self.catalog.changed();
    }

    pub(crate) fn begin(&mut self, source: &Source, loading: Loading) -> bool {
        self.clock += 1;
        let clock = self.clock;
        let Some(feed) = self.feeds.get_mut(source) else {
            if loading != Loading::First {
                return false;
            }
            let mut feed = Feed::new();
            feed.used = clock;
            self.feeds.insert(source.clone(), feed);
            self.evict();
            self.catalog.changed();
            return true;
        };
        feed.used = clock;
        let wanted = match loading {
            Loading::First => false,
            Loading::More => {
                feed.loading == Loading::Idle && feed.next.is_some() && feed.error.is_none()
            }
            Loading::Idle => false,
        };
        if wanted {
            feed.loading = loading;
            feed.revision.changed();
        }
        wanted
    }

    pub(crate) fn cursor(&self, source: &Source, loading: Loading) -> Option<Cursor> {
        match loading {
            Loading::More => self.feeds.get(source)?.next.clone(),
            _ => None,
        }
    }

    pub(crate) fn landed(&mut self, source: &Source, loading: Loading, result: Result<Listing>) {
        let Some(feed) = self.feeds.get_mut(source) else {
            return;
        };
        feed.loading = Loading::Idle;
        feed.revision.changed();
        match result {
            Err(error) => feed.error = Some(error.to_string()),
            Ok(listing) => {
                feed.error = None;
                feed.next = listing.page.next;
                match loading {
                    Loading::More => {
                        let known: std::collections::HashSet<(u8, u64)> =
                            feed.entries.iter().map(Entry::key).collect();
                        feed.entries.extend(
                            listing
                                .page
                                .items
                                .into_iter()
                                .filter(|entry| !known.contains(&entry.key())),
                        );
                    }
                    _ => {
                        feed.entries = listing.page.items;
                        feed.ranking = listing.ranking;
                        feed.head = listing.head;
                    }
                }
            }
        }
    }

    pub(crate) fn retry(&mut self, source: &Source) {
        if let Some(feed) = self.feeds.get_mut(source) {
            feed.error = None;
            feed.revision.changed();
        }
    }

    pub(crate) fn invalidate(&mut self, source: &Source) {
        if self.feeds.remove(source).is_some() {
            self.catalog.changed();
        }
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

    pub(crate) fn more_notices(&mut self, more: Page<pixiv_api::Notification>) {
        if let Some(page) = self.notices.ready_mut(&()) {
            page.append(more);
            self.catalog.changed();
        }
    }

    pub(crate) fn begin_thread(&mut self, subject: Subject, more: bool) -> Option<Option<Cursor>> {
        let thread = self.threads.entry(subject).or_insert_with(|| Thread {
            comments: Vec::new(),
            next: None,
            loading: false,
            error: None,
            replies: HashMap::new(),
        });
        let first = thread.comments.is_empty() && thread.next.is_none();
        let wanted = !thread.loading && (first && !more || more && thread.next.is_some());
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
        subject: Subject,
        more: bool,
        result: Result<Page<Comment>>,
    ) {
        let Some(thread) = self.threads.get_mut(&subject) else {
            return;
        };
        thread.loading = false;
        match result {
            Ok(page) => {
                if more {
                    thread.comments.extend(page.items);
                } else {
                    thread.comments = page.items;
                }
                thread.next = page.next;
            }
            Err(error) => thread.error = Some(error.to_string()),
        }
        self.catalog.changed();
    }

    pub(crate) fn begin_replies(&mut self, subject: Subject, comment: CommentId) -> bool {
        let Some(thread) = self.threads.get_mut(&subject) else {
            return false;
        };
        if matches!(
            thread.replies.get(&comment),
            Some(Loadable::Loading | Loadable::Ready(_))
        ) {
            thread.replies.remove(&comment);
            self.catalog.changed();
            return false;
        }
        thread.replies.insert(comment, Loadable::Loading);
        self.catalog.changed();
        true
    }

    pub(crate) fn replies_landed(
        &mut self,
        subject: Subject,
        comment: CommentId,
        result: Result<Page<Comment>>,
    ) {
        if let Some(thread) = self.threads.get_mut(&subject) {
            thread.replies.insert(
                comment,
                Loadable::from_result(result.map(|page| page.items)),
            );
            self.catalog.changed();
        }
    }

    pub(crate) fn add_comment(
        &mut self,
        subject: Subject,
        parent: Option<CommentId>,
        comment: Comment,
    ) {
        let Some(thread) = self.threads.get_mut(&subject) else {
            return;
        };
        match parent {
            Some(parent) => {
                if let Some(Loadable::Ready(replies)) = thread.replies.get_mut(&parent) {
                    replies.push(comment);
                } else {
                    thread
                        .replies
                        .insert(parent, Loadable::Ready(vec![comment]));
                }
                if let Some(parent) = thread.comments.iter_mut().find(|known| known.id == parent) {
                    parent.has_replies = true;
                }
            }
            None => thread.comments.insert(0, comment),
        }
        self.catalog.changed();
    }

    pub(crate) fn remove_comment(&mut self, subject: Subject, comment: CommentId) {
        if let Some(thread) = self.threads.get_mut(&subject) {
            thread.comments.retain(|known| known.id != comment);
            for replies in thread.replies.values_mut() {
                if let Loadable::Ready(replies) = replies {
                    replies.retain(|known| known.id != comment);
                }
            }
            self.catalog.changed();
        }
    }

    pub(crate) fn patch_illust(&mut self, id: IllustId, change: impl Fn(&Illust) -> Illust) {
        let patch = |illust: &mut Arc<Illust>| {
            if illust.id == id {
                *illust = Arc::new(change(illust));
                true
            } else {
                false
            }
        };
        let mut changed = false;
        for illust in self.illusts.values_mut() {
            changed |= patch(illust);
        }
        for feed in self.feeds.values_mut() {
            let mut touched = false;
            for entry in feed.entries.iter_mut().chain(feed.ranking.iter_mut()) {
                if let Entry::Illust(illust) = entry {
                    touched |= patch(illust);
                }
            }
            if touched {
                feed.revision.changed();
                changed = true;
            }
        }
        if changed {
            self.catalog.changed();
        }
    }

    pub(crate) fn patch_novel(&mut self, id: NovelId, change: impl Fn(&Novel) -> Novel) {
        let patch = |novel: &mut Arc<Novel>| {
            if novel.id == id {
                *novel = Arc::new(change(novel));
                true
            } else {
                false
            }
        };
        let mut changed = false;
        for novel in self.novels.values_mut() {
            changed |= patch(novel);
        }
        for feed in self.feeds.values_mut() {
            let mut touched = false;
            for entry in feed.entries.iter_mut().chain(feed.ranking.iter_mut()) {
                if let Entry::Novel(novel) = entry {
                    touched |= patch(novel);
                }
            }
            if touched {
                feed.revision.changed();
                changed = true;
            }
        }
        if changed {
            self.catalog.changed();
        }
    }

    pub(crate) fn patch_follow(&mut self, user: UserId, followed: bool) {
        for profile in self.profiles.values_mut() {
            if profile.user.id == user {
                let mut changed = (**profile).clone();
                changed.user.followed = followed;
                *profile = Arc::new(changed);
            }
        }
        for illust in self.illusts.values_mut() {
            if illust.user.id == user {
                let mut changed = (**illust).clone();
                changed.user.followed = followed;
                *illust = Arc::new(changed);
            }
        }
        for novel in self.novels.values_mut() {
            if novel.user.id == user {
                let mut changed = (**novel).clone();
                changed.user.followed = followed;
                *novel = Arc::new(changed);
            }
        }
        for feed in self.feeds.values_mut() {
            let mut touched = false;
            for entry in &mut feed.entries {
                if let Entry::User(preview) = entry
                    && preview.user.id == user
                {
                    let mut changed = (**preview).clone();
                    changed.user.followed = followed;
                    *preview = Arc::new(changed);
                    touched = true;
                }
            }
            if touched {
                feed.revision.changed();
            }
        }
        self.catalog.changed();
    }

    fn evict(&mut self) {
        if self.feeds.len() <= KEPT_LISTINGS {
            return;
        }
        let mut ages: Vec<(u64, Source)> = self
            .feeds
            .iter()
            .map(|(source, feed)| (feed.used, source.clone()))
            .collect();
        ages.sort_by_key(|(used, _)| *used);
        let surplus = self.feeds.len() - KEPT_LISTINGS;
        for (_, source) in ages.into_iter().take(surplus) {
            self.feeds.remove(&source);
        }
    }
}

impl std::fmt::Debug for Feeds {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Feeds")
            .field("feeds", &self.feeds.len())
            .finish_non_exhaustive()
    }
}
