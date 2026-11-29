use browser_store::{SpaceId, Store, WindowBounds, WindowState};

use crate::support;

fn window(space: SpaceId) -> WindowState {
    WindowState {
        active_space: Some(space),
        bounds: Some(WindowBounds {
            width: 1280,
            height: 800,
        }),
        maximized: true,
    }
}

#[test]
fn last_window_keeps_only_the_latest_save_across_reopen() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("browser.sqlite");
    let store = Store::open(&path).unwrap();
    assert_eq!(store.last_window().unwrap(), None);
    let (_, space) = support::space(&store, "Home");
    store.save_window(WindowState {
        active_space: None,
        bounds: None,
        maximized: false,
    });
    store.save_window(window(space));
    drop(store);

    let store = Store::open(&path).unwrap();
    assert_eq!(store.last_window().unwrap(), Some(window(space)));
}

#[test]
fn last_window_forgets_removed_spaces() {
    let store = Store::in_memory().unwrap();
    let (_, space) = support::space(&store, "Home");
    store.save_window(window(space));
    store.remove_space(space);
    store.flush().unwrap();
    assert_eq!(
        store.last_window().unwrap(),
        Some(WindowState {
            active_space: None,
            ..window(space)
        })
    );

    store.save_window(window(space));
    store.flush().unwrap();
    assert_eq!(store.last_window().unwrap().unwrap().active_space, None);
}
