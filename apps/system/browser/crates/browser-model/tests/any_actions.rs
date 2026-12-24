use std::collections::HashSet;

use browser_model::{
    Arrangement, FavoriteId, FolderId, Home, LivePage, Loaded, Model, Names, Node, PinPlace,
    PinnedItem, PinnedTabId, Placement, ProfileId, ProfileKey, Row, Slot, SpaceId, TabId, Target,
    WindowId,
};
use browser_store::Store;
use rikka_test_property::{Property, Source, StateMachine};

struct Still;

impl LivePage for Still {
    type View = ();

    fn view(&self) -> &() {
        &()
    }
}

const NAMES: Names = Names {
    profile: || "Personal".to_owned(),
    numbered_profile: |number| format!("Profile {number}"),
    space: || "Home".to_owned(),
    numbered_space: |number| format!("Space {number}"),
    folder: || "Folder".to_owned(),
};

struct Browsing {
    model: Model<Still>,
}

#[derive(Clone, Debug)]
enum Action {
    Open(WindowId, Option<TabId>, bool),
    Close(WindowId, TabId),
    Select(WindowId, TabId),
    SelectSlot(WindowId, Slot),
    Drop(WindowId, Row, Target),
    TogglePin(WindowId, TabId),
    Favorite(WindowId, TabId),
    RemoveFavorite(FavoriteId),
    AddFolder(WindowId, PinPlace),
    ToggleFolder(FolderId),
    DeleteFolder(FolderId),
    AddSpace(WindowId),
    SwitchSpace(WindowId, SpaceId),
    MoveToSpace(WindowId, TabId, SpaceId),
    SetSpaceProfile(SpaceId, ProfileId),
    DeleteSpace(SpaceId),
    AddProfile,
    AddWindow(bool),
    RemoveWindow(WindowId),
    ReopenPrivate(WindowId),
    Split(WindowId, TabId, TabId, bool),
    Separate(TabId),
    Restart,
}

impl Browsing {
    fn new() -> Browsing {
        let store = Store::in_memory().expect("a store");
        let mut model = loaded(store);
        model.add_window(false);
        Browsing { model }
    }

    fn windows(&self) -> Vec<WindowId> {
        self.model.windows.iter().map(|layout| layout.id).collect()
    }

    fn tabs(&self) -> Vec<TabId> {
        let mut tabs: Vec<TabId> = self
            .model
            .windows
            .iter()
            .flat_map(|layout| layout.tabs())
            .collect();
        tabs.sort_unstable();
        tabs
    }

    fn spaces(&self) -> Vec<SpaceId> {
        self.model
            .spaces
            .list()
            .iter()
            .map(|space| space.id)
            .collect()
    }

    fn items(&self) -> Vec<PinnedItem> {
        fn gather(nodes: &[Node], items: &mut Vec<PinnedItem>) {
            for node in nodes {
                items.push(node.item());
                if let Node::Folder(folder) = node {
                    gather(&folder.children, items);
                }
            }
        }
        let mut items = Vec::new();
        for space in self.spaces() {
            gather(self.model.pinned.tree(space), &mut items);
        }
        items
    }

    fn pins(&self) -> Vec<PinnedTabId> {
        self.items()
            .into_iter()
            .filter_map(|item| match item {
                PinnedItem::Tab(pin) => Some(pin),
                PinnedItem::Folder(_) => None,
            })
            .collect()
    }

    fn folders(&self) -> Vec<FolderId> {
        self.items()
            .into_iter()
            .filter_map(|item| match item {
                PinnedItem::Folder(folder) => Some(folder),
                PinnedItem::Tab(_) => None,
            })
            .collect()
    }

    fn favorites(&self) -> Vec<FavoriteId> {
        self.model
            .profiles
            .list()
            .iter()
            .flat_map(|profile| self.model.favorites.order(profile.id))
            .collect()
    }

    fn place(&self, source: &mut Source) -> PinPlace {
        let folders = self.folders();
        PinPlace {
            parent: some_of(source, &folders).filter(|_| source.bool()),
            index: source.below(5),
        }
    }

    fn assert_sound(&self, after: &Action) {
        let model = &self.model;
        let mut held = HashSet::new();
        for layout in model.windows.iter() {
            assert!(
                layout.active().is_none_or(|tab| layout.holds(tab)),
                "shows a tab it does not hold: {after:?}"
            );
            for tab in layout.tabs() {
                assert!(held.insert(tab), "{tab:?} is in two places: {after:?}");
                let entry = model.tab(tab).expect("a held tab exists");
                let profile = match entry.home {
                    Home::Today(space) => {
                        let (kept, _) = layout.place_in_today(tab).expect("a tab of today");
                        assert_eq!(kept, space, "{tab:?} after {after:?}");
                        space
                            .and_then(|space| model.spaces.get(space))
                            .map(|space| space.profile)
                    }
                    Home::Pinned(pin) => {
                        assert_eq!(layout.slot_of(tab), Some(Slot::Pinned(pin)));
                        let (space, _) = model.pinned.pin(pin).expect("the pin exists");
                        model.spaces.get(space).map(|space| space.profile)
                    }
                    Home::Favorite(favorite) => {
                        assert_eq!(layout.slot_of(tab), Some(Slot::Favorite(favorite)));
                        model.favorites.find(favorite).map(|(profile, _)| profile)
                    }
                };
                let expected = match layout.private {
                    true => ProfileKey::Private,
                    false => ProfileKey::Persistent(profile.expect("a profile")),
                };
                assert_eq!(entry.profile, expected, "{tab:?} after {after:?}");
            }
        }
        for group in model.splits.all() {
            assert!(group.panes().len() >= 2, "a lone pane after {after:?}");
            assert!(group.holds(group.focus()));
            let whole: f32 = group.shares().iter().sum();
            assert!((whole - 1.0).abs() < 0.001, "{group:?} after {after:?}");
        }
    }

    fn restart(&mut self) {
        let before = &self.model;
        let store = before.store().clone();
        store.save_session(before.session());
        store.flush().expect("the store writes");
        let read = Loaded::read(&store).expect("the store reads");
        let mut after = Model::<Still>::load(store, &read, NAMES);

        assert_eq!(before.spaces.list(), after.spaces.list());
        assert_eq!(before.profiles.list(), after.profiles.list());
        for profile in before.profiles.list() {
            assert_eq!(
                before.favorites.order(profile.id),
                after.favorites.order(profile.id)
            );
        }
        for space in before.spaces.list() {
            assert_eq!(before.pinned.tree(space.id), after.pinned.tree(space.id));
        }

        let kept: Vec<_> = before
            .windows
            .iter()
            .filter(|layout| !layout.private)
            .collect();
        let reopening = read.reopening();
        assert_eq!(kept.len(), reopening.len());
        for (was, reopening) in kept.into_iter().zip(&reopening) {
            let window = after.add_window(false);
            after.reopen_window(window, reopening);
            let is = after.window(window).expect("the reopened window");
            assert_eq!(was.space(), is.space());
            let reachable = |tab: &TabId| match before.tab(*tab).map(|tab| (tab.home, tab.profile))
            {
                Some((Home::Favorite(_), ProfileKey::Persistent(profile))) => before
                    .spaces
                    .list()
                    .iter()
                    .any(|space| space.profile == profile),
                _ => true,
            };
            let strip: Vec<TabId> = was.strip().into_iter().filter(reachable).collect();
            assert_eq!(strip, is.strip());
            if was.active().as_ref().is_some_and(reachable) {
                assert_eq!(was.active(), is.active());
            }
            for tab in strip {
                let home = |model: &Model<Still>| model.tab(tab).map(|tab| tab.home);
                assert_eq!(home(before), home(&after));
            }
        }
        if after.windows.iter().next().is_none() {
            after.add_window(false);
        }
        self.model = after;
    }
}

fn loaded(store: Store) -> Model<Still> {
    let read = Loaded::read(&store).expect("the store reads");
    Model::load(store, &read, NAMES)
}

fn some_of<T: Clone>(source: &mut Source, items: &[T]) -> Option<T> {
    (!items.is_empty()).then(|| source.pick(items))
}

impl StateMachine for Browsing {
    type Operation = Action;

    fn operation(&self, source: &mut Source) -> Action {
        let window = source.pick(&self.windows());
        let space = source.pick(&self.spaces());
        let tabs = self.tabs();
        let Some(tab) = some_of(source, &tabs) else {
            return Action::Open(window, None, source.bool());
        };
        let other = source.pick(&tabs);
        let folders = self.folders();
        let favorites = self.favorites();
        let slots: Vec<Slot> = self
            .pins()
            .into_iter()
            .map(Slot::Pinned)
            .chain(favorites.iter().copied().map(Slot::Favorite))
            .collect();
        let rows: Vec<Row> = tabs
            .iter()
            .copied()
            .map(Row::Tab)
            .chain(self.items().into_iter().map(Row::Pin))
            .chain(favorites.iter().copied().map(Row::Favorite))
            .collect();
        let open = Action::Open(window, Some(tab), source.bool());
        match source.below(28) {
            0..=3 => open,
            4 => Action::Close(window, tab),
            5 => Action::Select(window, tab),
            6..=7 => some_of(source, &slots).map_or(open, |slot| Action::SelectSlot(window, slot)),
            8..=11 => {
                let target = match source.below(3) {
                    0 => Target::Today(source.below(5)),
                    1 => Target::Pinned(self.place(source)),
                    _ => Target::Favorites(source.below(5)),
                };
                Action::Drop(window, source.pick(&rows), target)
            }
            12 => Action::TogglePin(window, tab),
            13 => Action::Favorite(window, tab),
            14 => some_of(source, &favorites).map_or(open, Action::RemoveFavorite),
            15 => Action::AddFolder(window, self.place(source)),
            16 => some_of(source, &folders).map_or(open, Action::ToggleFolder),
            17 => some_of(source, &folders).map_or(open, Action::DeleteFolder),
            18 => Action::AddSpace(window),
            19 => Action::SwitchSpace(window, space),
            20 => Action::MoveToSpace(window, tab, space),
            21 => {
                let profiles = self.model.profiles.list();
                Action::SetSpaceProfile(space, profiles[source.below(profiles.len())].id)
            }
            22 => match source.below(3) {
                0 => Action::DeleteSpace(space),
                1 => Action::AddProfile,
                _ => Action::ReopenPrivate(window),
            },
            23 => Action::AddWindow(source.chance(0.3)),
            24 => Action::RemoveWindow(window),
            25 => Action::Split(window, tab, other, source.bool()),
            26 => Action::Separate(tab),
            _ => Action::Restart,
        }
    }

    fn apply(&mut self, action: &Action) {
        let model = &mut self.model;
        match action.clone() {
            Action::Open(window, opener, focus) => {
                let placement = opener.map_or(Placement::Top, Placement::After);
                let address = "https://example.com/".to_owned();
                model.open_tab(window, Some(address), placement, focus);
            }
            Action::Close(window, tab) => {
                model.close_tab(window, tab);
            }
            Action::Select(window, tab) => model.select(window, tab),
            Action::SelectSlot(window, slot) => {
                let private = model.window(window).is_some_and(|layout| layout.private);
                if !private {
                    model.select_slot(window, slot);
                }
            }
            Action::Drop(window, row, target) => {
                model.drop_row(window, row, target);
            }
            Action::TogglePin(window, tab) => {
                model.toggle_pin(window, tab);
            }
            Action::Favorite(window, tab) => {
                model.favorite(window, tab);
            }
            Action::RemoveFavorite(favorite) => model.remove_favorite(favorite),
            Action::AddFolder(window, place) => {
                model.add_folder(window, place);
            }
            Action::ToggleFolder(folder) => model.toggle_folder(folder),
            Action::DeleteFolder(folder) => model.delete_folder(folder),
            Action::AddSpace(window) => {
                model.add_space(window);
            }
            Action::SwitchSpace(window, space) => model.switch_space(window, space),
            Action::MoveToSpace(window, tab, space) => {
                model.move_to_space(window, tab, space);
            }
            Action::SetSpaceProfile(space, profile) => model.set_space_profile(space, profile),
            Action::DeleteSpace(space) => {
                model.delete_space(space);
            }
            Action::AddProfile => {
                model.add_profile();
            }
            Action::AddWindow(private) => {
                model.add_window(private);
            }
            Action::RemoveWindow(window) => {
                model.remove_window(window);
                if model.windows.iter().next().is_none() {
                    model.add_window(false);
                }
            }
            Action::ReopenPrivate(window) => {
                model.reopen_private(window);
            }
            Action::Split(window, anchor, tab, after) => {
                model.split_beside(window, anchor, tab, Arrangement::SideBySide, after);
            }
            Action::Separate(tab) => {
                model.separate_pane(tab);
            }
            Action::Restart => self.restart(),
        }
        self.model.tidy_splits();
        self.assert_sound(action);
    }
}

#[test]
fn any_actions_keep_windows_and_the_store_in_step() {
    Property::new()
        .cases(96)
        .steps(1..=50)
        .check_machine(Browsing::new);
}
