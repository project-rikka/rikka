use std::collections::HashMap;
use std::sync::Arc;

use rikka_app::prelude::*;
use twitter_client::{Client, Engagers, Feed, People, ProfileTab, Ranking, SearchTab};
use twitter_core::{
    Cursor, Entry, List, ListId, NotificationTab, Page, Patch, Post, Result, TweetId, User, UserId,
    UserPatch,
};

const KEPT_FEEDS: usize = 24;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum FeedKey {
    Home(Feed),
    Conversation(TweetId),
    Profile {
        user: UserId,
        handle: String,
        tab: ProfileTab,
    },
    Search {
        query: String,
        tab: SearchTab,
    },
    Notifications(NotificationTab),
    Bookmarks,
    OwnLists,
    UserLists(String),
    List(ListId),
    ListMembers(ListId),
    People {
        handle: String,
        kind: People,
    },
    Engagers {
        tweet: TweetId,
        kind: Engagers,
    },
    Trends,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Loading {
    Idle,
    First,
    Older,
    Newer,
}

pub(crate) enum Loaded {
    Page(Page),
    Conversation { focal: Option<Post>, page: Page },
}

pub(crate) struct Timeline {
    pub(crate) page: Page,
    pub(crate) focal: Option<Post>,
    pub(crate) loading: Loading,
    pub(crate) error: Option<String>,
    pub(crate) exhausted: bool,
    pub(crate) place: Place,
    revision: Revision,
    used: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Profile {
    Loading,
    Ready(Arc<User>),
    Failed(String),
}

#[derive(State)]
pub(crate) struct Feeds {
    #[untracked]
    timelines: HashMap<FeedKey, Timeline>,
    #[untracked]
    profiles: HashMap<String, Profile>,
    #[untracked]
    lists: HashMap<ListId, List>,
    catalog: Revision,
    #[untracked]
    clock: u64,
}

impl Timeline {
    fn new() -> Timeline {
        Timeline {
            page: Page::default(),
            focal: None,
            loading: Loading::First,
            error: None,
            exhausted: false,
            place: Place::new(),
            revision: Revision::new(),
            used: 0,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.page.entries.is_empty() && self.focal.is_none()
    }
}

impl Feeds {
    pub(crate) fn new() -> Feeds {
        Feeds {
            timelines: HashMap::new(),
            profiles: HashMap::new(),
            lists: HashMap::new(),
            catalog: Revision::new(),
            clock: 0,
        }
    }

    pub(crate) fn timeline(&self, key: &FeedKey) -> Option<&Timeline> {
        self.catalog.read();
        let timeline = self.timelines.get(key)?;
        timeline.revision.read();
        Some(timeline)
    }

    pub(crate) fn profile(&self, handle: &str) -> Option<&Profile> {
        self.catalog.read();
        self.profiles.get(&handle.to_lowercase())
    }

    pub(crate) fn list(&self, list: ListId) -> Option<&List> {
        self.catalog.read();
        self.lists.get(&list)
    }

    pub(crate) fn clear(&mut self) {
        self.timelines.clear();
        self.profiles.clear();
        self.lists.clear();
        self.catalog.changed();
    }

    pub(crate) fn begin(&mut self, key: &FeedKey, loading: Loading) -> bool {
        self.clock += 1;
        let clock = self.clock;
        if !self.timelines.contains_key(key) {
            self.timelines.insert(key.clone(), Timeline::new());
            self.catalog.changed();
            self.evict();
            if let Some(timeline) = self.timelines.get_mut(key) {
                timeline.used = clock;
            }
            return true;
        }
        let Some(timeline) = self.timelines.get_mut(key) else {
            return false;
        };
        timeline.used = clock;
        let wanted = match loading {
            Loading::First => timeline.is_empty() && timeline.loading == Loading::Idle,
            Loading::Older => {
                timeline.loading == Loading::Idle
                    && !timeline.exhausted
                    && timeline.page.bottom.is_some()
                    && timeline.error.is_none()
            }
            Loading::Newer => timeline.loading == Loading::Idle,
            Loading::Idle => false,
        };
        if wanted {
            timeline.loading = loading;
            timeline.error = None;
            timeline.revision.changed();
        }
        wanted
    }

    pub(crate) fn cursor(&self, key: &FeedKey, loading: Loading) -> Option<Cursor> {
        let timeline = self.timelines.get(key)?;
        match loading {
            Loading::Older => timeline.page.bottom.clone(),
            Loading::Newer if matches!(key, FeedKey::Home(_) | FeedKey::Notifications(_)) => {
                timeline.page.top.clone()
            }
            _ => None,
        }
    }

    pub(crate) fn landed(&mut self, key: &FeedKey, loading: Loading, result: Result<Loaded>) {
        let Some(timeline) = self.timelines.get_mut(key) else {
            return;
        };
        timeline.loading = Loading::Idle;
        timeline.revision.changed();
        match result {
            Err(error) => timeline.error = Some(error.to_string()),
            Ok(Loaded::Conversation { focal, page }) => {
                if focal.is_some() && (loading == Loading::First || timeline.focal.is_none()) {
                    timeline.focal = focal;
                }
                merge(timeline, loading, page);
            }
            Ok(Loaded::Page(page)) => merge(timeline, loading, page),
        }
    }

    pub(crate) fn expand(&mut self, key: &FeedKey, more: Page) {
        if let Some(timeline) = self.timelines.get_mut(key) {
            let bottom = timeline.page.bottom.clone();
            timeline
                .page
                .entries
                .retain(|entry| !matches!(entry, Entry::More(_)));
            timeline.page.append(more);
            timeline.page.bottom = bottom;
            timeline.revision.changed();
        }
    }

    pub(crate) fn begin_profile(&mut self, handle: &str) -> bool {
        let handle = handle.to_lowercase();
        if matches!(
            self.profiles.get(&handle),
            Some(Profile::Ready(_) | Profile::Loading)
        ) {
            return false;
        }
        self.profiles.insert(handle, Profile::Loading);
        self.catalog.changed();
        true
    }

    pub(crate) fn profile_landed(&mut self, handle: &str, result: Result<Arc<User>>) {
        let profile = match result {
            Ok(user) => Profile::Ready(user),
            Err(error) => Profile::Failed(error.to_string()),
        };
        self.profiles.insert(handle.to_lowercase(), profile);
        self.catalog.changed();
    }

    pub(crate) fn refresh_profile(&mut self, handle: &str) {
        self.profiles.remove(&handle.to_lowercase());
        self.catalog.changed();
    }

    pub(crate) fn list_landed(&mut self, list: List) {
        self.lists.insert(list.id, list);
        self.catalog.changed();
    }

    pub(crate) fn patch(&mut self, tweet: TweetId, patch: Patch) {
        for timeline in self.timelines.values_mut() {
            let mut changed = timeline.page.patch(tweet, patch);
            if let Some(focal) = &mut timeline.focal
                && focal.tweet.id == tweet
            {
                focal.tweet = Arc::new(focal.tweet.patched(patch));
                changed = true;
            }
            if changed {
                timeline.revision.changed();
            }
        }
    }

    pub(crate) fn patch_user(&mut self, user: UserId, patch: UserPatch) {
        for timeline in self.timelines.values_mut() {
            if timeline.page.patch_user(user, patch) {
                timeline.revision.changed();
            }
        }
        let mut changed = false;
        for profile in self.profiles.values_mut() {
            if let Profile::Ready(known) = profile
                && known.id == user
            {
                *known = Arc::new(twitter_core::patched_user(known, patch));
                changed = true;
            }
        }
        if changed {
            self.catalog.changed();
        }
    }

    pub(crate) fn replace(&mut self, fresh: &Arc<twitter_core::Tweet>) {
        for timeline in self.timelines.values_mut() {
            let mut changed = timeline.page.replace(fresh);
            if let Some(focal) = &mut timeline.focal
                && focal.tweet.id == fresh.id
            {
                focal.tweet = Arc::clone(fresh);
                changed = true;
            }
            if changed {
                timeline.revision.changed();
            }
        }
    }

    pub(crate) fn remove_tweet(&mut self, tweet: TweetId) {
        for timeline in self.timelines.values_mut() {
            if timeline.page.remove_tweet(tweet) {
                timeline.revision.changed();
            }
        }
    }

    pub(crate) fn prepend_post(&mut self, key: &FeedKey, post: Post) {
        if let Some(timeline) = self.timelines.get_mut(key) {
            timeline.page.entries.insert(0, Entry::Post(post));
            timeline.revision.changed();
        }
    }

    pub(crate) fn add_reply(&mut self, focal: TweetId, post: Post) {
        if let Some(timeline) = self.timelines.get_mut(&FeedKey::Conversation(focal)) {
            let at = timeline
                .page
                .entries
                .iter()
                .position(|entry| !entry.mentions_tweet(focal))
                .unwrap_or(timeline.page.entries.len());
            timeline.page.entries.insert(at, Entry::Post(post));
            timeline.revision.changed();
        }
    }

    pub(crate) fn invalidate(&mut self, key: &FeedKey) {
        if self.timelines.remove(key).is_some() {
            self.catalog.changed();
        }
    }

    fn evict(&mut self) {
        if self.timelines.len() <= KEPT_FEEDS {
            return;
        }
        let mut ages: Vec<(u64, FeedKey)> = self
            .timelines
            .iter()
            .filter(|(key, _)| {
                !matches!(
                    key,
                    FeedKey::Home(_) | FeedKey::Notifications(_) | FeedKey::Trends
                )
            })
            .map(|(key, timeline)| (timeline.used, key.clone()))
            .collect();
        ages.sort_by_key(|(used, _)| *used);
        let surplus = self.timelines.len() - KEPT_FEEDS;
        for (_, key) in ages.into_iter().take(surplus) {
            self.timelines.remove(&key);
        }
    }
}

fn merge(timeline: &mut Timeline, loading: Loading, page: Page) {
    match loading {
        Loading::Older => {
            let before = timeline.page.entries.len();
            let reached_end = page.bottom.is_none() || page.bottom == timeline.page.bottom;
            timeline.page.append(page);
            timeline.exhausted = reached_end || timeline.page.entries.len() == before;
        }
        Loading::Newer if !timeline.page.entries.is_empty() => timeline.page.prepend(page),
        _ => {
            timeline.exhausted = page.bottom.is_none();
            timeline.page = page;
        }
    }
}

pub(crate) async fn fetch(client: Client, key: FeedKey, cursor: Option<Cursor>) -> Result<Loaded> {
    let page = match key {
        FeedKey::Home(feed) => client.home(feed, cursor, Vec::new()).await?,
        FeedKey::Conversation(tweet) => {
            let conversation = client
                .conversation(tweet, cursor, Ranking::Relevance)
                .await?;
            return Ok(Loaded::Conversation {
                focal: conversation.focal,
                page: conversation.page,
            });
        }
        FeedKey::Profile { user, handle, tab } => {
            let stub = User::new(user, handle.clone(), handle);
            client.profile_timeline(tab, Arc::new(stub), cursor).await?
        }
        FeedKey::Search { query, tab } => client.search(query, tab, cursor).await?,
        FeedKey::Notifications(tab) => client.notifications(tab, cursor).await?,
        FeedKey::Bookmarks => client.bookmarks(cursor).await?,
        FeedKey::OwnLists => client.own_lists(cursor).await?,
        FeedKey::UserLists(handle) => client.user_lists(handle, cursor).await?,
        FeedKey::List(list) => client.list_timeline(list, cursor).await?,
        FeedKey::ListMembers(list) => client.list_members(list, cursor).await?,
        FeedKey::People { handle, kind } => client.people(kind, handle, cursor).await?,
        FeedKey::Engagers { tweet, kind } => client.engagers(kind, tweet, cursor).await?,
        FeedKey::Trends => client.trends(cursor).await?,
    };
    Ok(Loaded::Page(page))
}

impl std::fmt::Debug for Feeds {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Feeds")
            .field("timelines", &self.timelines.len())
            .finish_non_exhaustive()
    }
}
