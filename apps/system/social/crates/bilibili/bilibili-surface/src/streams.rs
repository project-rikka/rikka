use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use bilibili_api::SuperChat;
use bilibili_danmaku::Item;
use rikka_sync::Mutex;
use rikka_ui::Observers;

const KEPT_CHAT: usize = 300;
const KEPT_LIVE_DANMAKU: usize = 200;
const SHOWN_SUPER_CHATS: usize = 3;

#[derive(Debug)]
pub(crate) struct DanmakuFeed {
    source: u64,
    live: bool,
    items: Mutex<(Arc<Vec<Item>>, u64)>,
    observers: Observers,
}

#[derive(Clone, Debug)]
pub(crate) struct DanmakuSnapshot {
    pub(crate) source: u64,
    pub(crate) items: Arc<Vec<Item>>,
    pub(crate) version: u64,
}

impl DanmakuFeed {
    pub(crate) fn new(source: u64, live: bool) -> DanmakuFeed {
        DanmakuFeed {
            source,
            live,
            items: Mutex::new((Arc::new(Vec::new()), 0)),
            observers: Observers::new(),
        }
    }

    pub(crate) fn snapshot(&self) -> DanmakuSnapshot {
        self.observers.read();
        let items = self.items.lock();
        DanmakuSnapshot {
            source: self.source,
            items: Arc::clone(&items.0),
            version: items.1,
        }
    }

    pub(crate) fn add(&self, added: impl IntoIterator<Item = Item>) {
        {
            let mut items = self.items.lock();
            let list = Arc::make_mut(&mut items.0);
            let before = list.len();
            list.extend(added);
            if list.len() == before {
                return;
            }
            if self.live && list.len() > KEPT_LIVE_DANMAKU {
                let surplus = list.len() - KEPT_LIVE_DANMAKU;
                list.drain(..surplus);
            }
            items.1 += 1;
        }
        self.observers.changed();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ChatLine {
    Said {
        name: String,
        text: String,
        medal: Option<(String, u8)>,
        own: bool,
    },
    Gift {
        name: String,
        gift: String,
        count: u64,
    },
    Notice(String),
}

#[derive(Debug, Default)]
struct Log {
    lines: VecDeque<Arc<ChatLine>>,
    super_chats: Vec<SuperChat>,
    audience: Option<String>,
}

#[derive(Debug, Default)]
pub(crate) struct LiveLog {
    log: Mutex<Log>,
    observers: Observers,
}

impl LiveLog {
    pub(crate) fn lines(&self) -> Vec<Arc<ChatLine>> {
        self.observers.read();
        self.log.lock().lines.iter().cloned().collect()
    }

    pub(crate) fn super_chats(&self) -> Vec<SuperChat> {
        self.observers.read();
        self.log.lock().super_chats.clone()
    }

    pub(crate) fn audience(&self) -> Option<String> {
        self.observers.read();
        self.log.lock().audience.clone()
    }

    pub(crate) fn say(&self, line: ChatLine) {
        {
            let mut log = self.log.lock();
            log.lines.push_back(Arc::new(line));
            while log.lines.len() > KEPT_CHAT {
                log.lines.pop_front();
            }
        }
        self.observers.changed();
    }

    pub(crate) fn super_chat(&self, chat: SuperChat) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        {
            let mut log = self.log.lock();
            log.super_chats
                .retain(|known| known.id != chat.id && known.ends_at > now);
            log.super_chats.insert(0, chat);
            log.super_chats.truncate(SHOWN_SUPER_CHATS);
        }
        self.observers.changed();
    }

    pub(crate) fn watched(&self, audience: String) {
        let audience = Some(audience).filter(|audience| !audience.is_empty());
        {
            let mut log = self.log.lock();
            if log.audience == audience {
                return;
            }
            log.audience = audience;
        }
        self.observers.changed();
    }
}
