use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Arc;

use bilibili_api::{
    Bvid, ChatMessage, ChatPage, Comment, CommentPage, CommentSort, Cursor, Dynamic, Entry, Folder,
    Listing, LiveRoom, Mid, Notice, NoticeKind, NoticePage, Relation, ReplyPage, Result, RoomId,
    Rpid, Source, Space, Thread, VideoDetail,
};
use rikka_app::prelude::*;
use social_surface::{Loadable, Shelf};

const KEPT_LISTINGS: usize = 32;
const KEPT_DETAILS: usize = 48;
const KEPT_THREADS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Loading {
    Idle,
    First,
    More,
}

pub(crate) struct Feed {
    pub(crate) entries: Vec<Entry>,
    pub(crate) next: Option<Cursor>,
    pub(crate) loading: Loading,
    pub(crate) error: Option<String>,
    pub(crate) place: Place,
    used: u64,
}

impl Feed {
    pub(crate) fn is_exhausted(&self) -> bool {
        self.next.is_none() && self.loading == Loading::Idle
    }
}

pub(crate) struct Discussion {
    pub(crate) sort: CommentSort,
    pub(crate) comments: Vec<Comment>,
    pub(crate) next: Option<String>,
    pub(crate) count: u64,
    pub(crate) closed: bool,
    pub(crate) loading: bool,
    pub(crate) started: bool,
    pub(crate) error: Option<String>,
    pub(crate) replies: HashMap<Rpid, Loadable<ReplyPage>>,
    used: u64,
}

impl Discussion {
    fn new(sort: CommentSort) -> Discussion {
        Discussion {
            used: 0,
            sort,
            comments: Vec::new(),
            next: None,
            count: 0,
            closed: false,
            loading: false,
            started: false,
            error: None,
            replies: HashMap::new(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Chat {
    pub(crate) messages: Vec<ChatMessage>,
    pub(crate) older: Option<u64>,
    pub(crate) loading: bool,
    pub(crate) started: bool,
    pub(crate) error: Option<String>,
    used: u64,
}

#[derive(Default)]
pub(crate) struct Notices {
    pub(crate) notices: Vec<Notice>,
    pub(crate) next: Option<(u64, i64)>,
    pub(crate) loading: bool,
    pub(crate) started: bool,
    pub(crate) error: Option<String>,
}

#[derive(State)]
pub(crate) struct Feeds {
    #[untracked]
    feeds: HashMap<Source, Feed>,
    #[untracked]
    pub(crate) videos: Shelf<Bvid, Arc<VideoDetail>>,
    #[untracked]
    pub(crate) spaces: Shelf<Mid, Arc<Space>>,
    #[untracked]
    pub(crate) dynamics: Shelf<String, Arc<Dynamic>>,
    #[untracked]
    pub(crate) rooms: Shelf<RoomId, Arc<LiveRoom>>,
    #[untracked]
    pub(crate) relations: HashMap<Bvid, Relation>,
    #[untracked]
    pub(crate) follows: HashMap<Mid, bool>,
    #[untracked]
    pub(crate) liked_dynamics: HashMap<String, bool>,
    #[untracked]
    pub(crate) folders: Option<Loadable<Vec<Folder>>>,
    #[untracked]
    discussions: HashMap<Thread, Discussion>,
    #[untracked]
    chats: HashMap<Mid, Chat>,
    #[untracked]
    notices: HashMap<NoticeKind, Notices>,
    catalog: Revision,
    #[untracked]
    clock: u64,
}

impl Feeds {
    pub(crate) fn new() -> Feeds {
        Feeds {
            feeds: HashMap::new(),
            videos: Shelf::new(KEPT_DETAILS),
            spaces: Shelf::new(KEPT_DETAILS),
            dynamics: Shelf::new(KEPT_DETAILS),
            rooms: Shelf::new(KEPT_DETAILS),
            relations: HashMap::new(),
            follows: HashMap::new(),
            liked_dynamics: HashMap::new(),
            folders: None,
            discussions: HashMap::new(),
            chats: HashMap::new(),
            notices: HashMap::new(),
            catalog: Revision::new(),
            clock: 0,
        }
    }

    pub(crate) fn seen(&self) -> &Feeds {
        self.catalog.read();
        self
    }

    pub(crate) fn changed(&mut self) {
        self.catalog.changed();
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.feeds.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        *self = Feeds {
            catalog: std::mem::replace(&mut self.catalog, Revision::new()),
            ..Feeds::new()
        };
        self.catalog.changed();
    }

    pub(crate) fn feed(&self, source: &Source) -> Option<&Feed> {
        self.catalog.read();
        self.feeds.get(source)
    }

    pub(crate) fn begin(&mut self, source: &Source, loading: Loading) -> Option<Option<Cursor>> {
        let clock = self.tick();
        let Some(feed) = self.feeds.get_mut(source) else {
            if loading != Loading::First {
                return None;
            }
            self.feeds.insert(
                source.clone(),
                Feed {
                    entries: Vec::new(),
                    next: None,
                    loading,
                    error: None,
                    place: Place::new(),
                    used: clock,
                },
            );
            evict_oldest(&mut self.feeds, KEPT_LISTINGS, |feed| feed.used);
            self.catalog.changed();
            return Some(None);
        };
        feed.used = clock;
        if loading != Loading::More || feed.loading != Loading::Idle || feed.error.is_some() {
            return None;
        }
        let next = feed.next.clone()?;
        feed.loading = Loading::More;
        self.catalog.changed();
        Some(Some(next))
    }

    pub(crate) fn landed(&mut self, source: &Source, loading: Loading, result: Result<Listing>) {
        let Some(feed) = self.feeds.get_mut(source) else {
            return;
        };
        feed.loading = Loading::Idle;
        match result {
            Err(error) => feed.error = Some(error.to_string()),
            Ok(listing) => {
                feed.error = None;
                feed.next = listing.next;
                match loading {
                    Loading::More => {
                        let known: std::collections::HashSet<String> =
                            feed.entries.iter().map(entry_key).collect();
                        feed.entries.extend(
                            listing
                                .entries
                                .into_iter()
                                .filter(|entry| !known.contains(&entry_key(entry))),
                        );
                    }
                    Loading::First | Loading::Idle => feed.entries = listing.entries,
                }
            }
        }
        self.catalog.changed();
    }

    pub(crate) fn forget(&mut self, source: &Source) {
        if self.feeds.remove(source).is_some() {
            self.catalog.changed();
        }
    }

    pub(crate) fn retry(&mut self, source: &Source) {
        if let Some(feed) = self.feeds.get_mut(source) {
            feed.error = None;
            self.catalog.changed();
        }
    }

    pub(crate) fn find_video(&self, bvid: &Bvid) -> Option<bilibili_api::Video> {
        self.catalog.read();
        if let Some(detail) = self.videos.ready(bvid) {
            return Some(detail.video.clone());
        }
        self.feeds.values().find_map(|feed| {
            feed.entries.iter().find_map(|entry| match entry {
                Entry::Video(video) if &video.bvid == bvid => Some(video.clone()),
                _ => None,
            })
        })
    }

    pub(crate) fn discussion(&self, thread: &Thread) -> Option<&Discussion> {
        self.catalog.read();
        self.discussions.get(thread)
    }

    pub(crate) fn begin_discussion(
        &mut self,
        thread: Thread,
        sort: CommentSort,
        more: bool,
    ) -> Option<Option<String>> {
        let used = self.tick();
        let discussion = self
            .discussions
            .entry(thread)
            .or_insert_with(|| Discussion::new(sort));
        if discussion.sort != sort {
            *discussion = Discussion::new(sort);
        }
        discussion.used = used;
        evict_oldest(&mut self.discussions, KEPT_THREADS, |discussion| {
            discussion.used
        });
        let discussion = self.discussions.get_mut(&thread)?;
        if discussion.loading || discussion.closed {
            return None;
        }
        let offset = match more {
            false if discussion.started => return None,
            false => None,
            true => Some(discussion.next.clone()?),
        };
        discussion.loading = true;
        discussion.started = true;
        discussion.error = None;
        self.catalog.changed();
        Some(offset)
    }

    pub(crate) fn discussion_landed(
        &mut self,
        thread: Thread,
        more: bool,
        result: Result<CommentPage>,
    ) {
        let Some(discussion) = self.discussions.get_mut(&thread) else {
            return;
        };
        discussion.loading = false;
        match result {
            Ok(page) => {
                if more {
                    let known: std::collections::HashSet<Rpid> = discussion
                        .comments
                        .iter()
                        .map(|comment| comment.rpid)
                        .collect();
                    discussion.comments.extend(
                        page.comments
                            .into_iter()
                            .filter(|comment| !known.contains(&comment.rpid)),
                    );
                } else {
                    discussion.comments = page.comments;
                    discussion.count = page.count;
                }
                discussion.closed = page.closed;
                discussion.next = page.next;
            }
            Err(error) => discussion.error = Some(error.to_string()),
        }
        self.catalog.changed();
    }

    pub(crate) fn reset_discussion(&mut self, thread: Thread) {
        if self.discussions.remove(&thread).is_some() {
            self.catalog.changed();
        }
    }

    pub(crate) fn toggle_replies(&mut self, thread: Thread, root: Rpid) -> bool {
        let Some(discussion) = self.discussions.get_mut(&thread) else {
            return false;
        };
        self.catalog.changed();
        if discussion.replies.remove(&root).is_some() {
            return false;
        }
        discussion.replies.insert(root, Loadable::Loading);
        true
    }

    pub(crate) fn replies_landed(&mut self, thread: Thread, root: Rpid, result: Result<ReplyPage>) {
        let Some(discussion) = self.discussions.get_mut(&thread) else {
            return;
        };
        let merged = match (discussion.replies.remove(&root), result) {
            (Some(Loadable::Ready(mut known)), Ok(page)) if page.page > 1 => {
                known.replies.extend(page.replies);
                known.page = page.page;
                known.more = page.more;
                Loadable::Ready(known)
            }
            (_, result) => Loadable::from_result(result),
        };
        discussion.replies.insert(root, merged);
        self.catalog.changed();
    }

    pub(crate) fn add_comment(&mut self, thread: Thread, comment: Comment) {
        let Some(discussion) = self.discussions.get_mut(&thread) else {
            return;
        };
        match comment.root {
            Some(root) => match discussion.replies.get_mut(&root) {
                Some(Loadable::Ready(page)) => page.replies.push(comment),
                _ => {
                    if let Some(parent) = discussion
                        .comments
                        .iter_mut()
                        .find(|known| known.rpid == root)
                    {
                        parent.replies.push(comment);
                        parent.reply_count += 1;
                    }
                }
            },
            None => {
                let at = discussion
                    .comments
                    .iter()
                    .take_while(|known| known.pinned)
                    .count();
                discussion.comments.insert(at, comment);
                discussion.count += 1;
            }
        }
        self.catalog.changed();
    }

    pub(crate) fn patch_comment(
        &mut self,
        thread: Thread,
        rpid: Rpid,
        change: impl Fn(&mut Comment),
    ) {
        let Some(discussion) = self.discussions.get_mut(&thread) else {
            return;
        };
        let mut visit = |comment: &mut Comment| {
            if comment.rpid == rpid {
                change(comment);
            }
            for reply in &mut comment.replies {
                if reply.rpid == rpid {
                    change(reply);
                }
            }
        };
        discussion.comments.iter_mut().for_each(&mut visit);
        for page in discussion.replies.values_mut() {
            if let Loadable::Ready(page) = page {
                page.replies.iter_mut().for_each(&mut visit);
            }
        }
        self.catalog.changed();
    }

    pub(crate) fn remove_comment(&mut self, thread: Thread, rpid: Rpid) {
        let Some(discussion) = self.discussions.get_mut(&thread) else {
            return;
        };
        discussion.comments.retain(|comment| comment.rpid != rpid);
        for comment in &mut discussion.comments {
            comment.replies.retain(|reply| reply.rpid != rpid);
        }
        for page in discussion.replies.values_mut() {
            if let Loadable::Ready(page) = page {
                page.replies.retain(|reply| reply.rpid != rpid);
            }
        }
        self.catalog.changed();
    }

    pub(crate) fn chat(&self, talker: Mid) -> Option<&Chat> {
        self.catalog.read();
        self.chats.get(&talker)
    }

    pub(crate) fn begin_chat(&mut self, talker: Mid, older: bool) -> Option<Option<u64>> {
        let used = self.tick();
        self.chats.entry(talker).or_default().used = used;
        evict_oldest(&mut self.chats, KEPT_THREADS, |chat| chat.used);
        let chat = self.chats.get_mut(&talker)?;
        if chat.loading {
            return None;
        }
        let cursor = match older {
            false => None,
            true => Some(chat.older?),
        };
        chat.loading = true;
        chat.started = true;
        chat.error = None;
        self.catalog.changed();
        Some(cursor)
    }

    pub(crate) fn chat_landed(&mut self, talker: Mid, older: bool, result: Result<ChatPage>) {
        let Some(chat) = self.chats.get_mut(&talker) else {
            return;
        };
        chat.loading = false;
        match result {
            Ok(page) => {
                let known: std::collections::HashSet<u64> =
                    chat.messages.iter().map(|message| message.seqno).collect();
                let fresh = page
                    .messages
                    .into_iter()
                    .filter(|message| !known.contains(&message.seqno));
                chat.messages.extend(fresh);
                chat.messages.sort_by_key(|message| message.seqno);
                if older || chat.older.is_none() {
                    chat.older = page.older;
                }
            }
            Err(error) => chat.error = Some(error.to_string()),
        }
        self.catalog.changed();
    }

    pub(crate) fn notices(&self, kind: NoticeKind) -> Option<&Notices> {
        self.catalog.read();
        self.notices.get(&kind)
    }

    pub(crate) fn begin_notices(
        &mut self,
        kind: NoticeKind,
        more: bool,
    ) -> Option<Option<(u64, i64)>> {
        let notices = self.notices.entry(kind).or_default();
        if notices.loading || (!more && notices.started) {
            return None;
        }
        let cursor = match more {
            false => None,
            true => Some(notices.next?),
        };
        notices.loading = true;
        notices.started = true;
        notices.error = None;
        self.catalog.changed();
        Some(cursor)
    }

    pub(crate) fn notices_landed(
        &mut self,
        kind: NoticeKind,
        more: bool,
        result: Result<NoticePage>,
    ) {
        let Some(notices) = self.notices.get_mut(&kind) else {
            return;
        };
        notices.loading = false;
        match result {
            Ok(page) => {
                if !more {
                    notices.notices.clear();
                }
                notices.notices.extend(page.notices);
                notices.next = page.next;
            }
            Err(error) => notices.error = Some(error.to_string()),
        }
        self.catalog.changed();
    }

    pub(crate) fn forget_notices(&mut self, kind: NoticeKind) {
        self.notices.remove(&kind);
        self.catalog.changed();
    }

    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }
}

fn evict_oldest<K: Clone + Eq + Hash, V>(
    map: &mut HashMap<K, V>,
    kept: usize,
    used: fn(&V) -> u64,
) {
    let surplus = map.len().saturating_sub(kept);
    if surplus == 0 {
        return;
    }
    let mut ages: Vec<(u64, K)> = map
        .iter()
        .map(|(key, value)| (used(value), key.clone()))
        .collect();
    ages.sort_unstable_by_key(|(used, _)| *used);
    for (_, key) in ages.into_iter().take(surplus) {
        map.remove(&key);
    }
}

pub(crate) fn entry_key(entry: &Entry) -> String {
    match entry {
        Entry::Video(video) => format!("v{}", video.bvid),
        Entry::User(user) => format!("u{}", user.owner.mid),
        Entry::Live(room) => format!("l{}", room.room),
        Entry::Dynamic(dynamic) => format!("d{}", dynamic.id),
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
