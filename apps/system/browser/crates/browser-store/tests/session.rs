use std::sync::Arc;

use browser_store::{
    PinnedPlace, Session, SessionSplit, SessionTab, SessionWindow, SpaceId, SpaceSession,
    SplitAxis, SplitMember, Store, TabRecord, Timestamp, WindowBounds,
};

use crate::support;

fn tab(store: &Store, url: &str, state: Option<Vec<u8>>) -> SessionTab {
    SessionTab {
        id: store.new_tab_id(),
        pinned: None,
        favorite: None,
        url: url.to_owned(),
        title: url.to_owned(),
        state: state.map(Arc::from),
        last_active: Timestamp::from_unix_millis(1_700_000_000_000),
        split: None,
    }
}

fn session(space: SpaceId, tabs: Vec<SessionTab>, active: usize) -> Session {
    Session {
        windows: vec![SessionWindow {
            active_space: Some(space),
            bounds: Some(WindowBounds {
                position: None,
                width: 1280,
                height: 800,
            }),
            maximized: true,
            spaces: vec![SpaceSession {
                space,
                active: tabs.get(active).map(|tab| tab.id),
                tabs,
            }],
            splits: Vec::new(),
        }],
    }
}

#[test]
fn session_round_trips() {
    let store = Store::in_memory().unwrap();
    let (_, space) = support::space(&store, "Home");
    let pinned = store.pin_tab(PinnedPlace::root(space), "https://mail.example/", None);
    let group = store.new_split_group_id();
    let mut live = tab(&store, "https://mail.example/inbox", Some(vec![7; 40_000]));
    live.pinned = Some(pinned);
    let mut left = tab(&store, "https://a.example/", Some(vec![1, 2, 3]));
    left.split = Some(SplitMember { group, order: 0 });
    let mut right = tab(&store, "https://b.example/", None);
    right.split = Some(SplitMember { group, order: 1 });
    let mut saved = session(space, vec![live, left, right], 1);
    saved.windows[0].splits.push(SessionSplit {
        group,
        axis: SplitAxis::Horizontal,
        shares: vec![0.25, 0.75],
    });

    store.save_session(saved.clone());
    store.flush().unwrap();
    assert_eq!(store.load_session().unwrap(), saved);
}

#[test]
fn closed_tab_pops_without_flush() {
    let store = Store::in_memory().unwrap();
    let (_, space) = support::space(&store, "Home");
    for url in ["https://first.example/", "https://second.example/"] {
        store.push_closed_tab(
            space,
            TabRecord {
                url: url.to_owned(),
                title: url.to_owned(),
                state: None,
            },
        );
    }

    let popped: Vec<String> = std::iter::from_fn(|| store.pop_closed_tab().unwrap())
        .map(|(closed, restored)| {
            assert_eq!(closed.url, restored.tab.url);
            assert_eq!(restored.space, space);
            restored.tab.url
        })
        .collect();
    assert_eq!(
        popped,
        ["https://second.example/", "https://first.example/"]
    );
}
