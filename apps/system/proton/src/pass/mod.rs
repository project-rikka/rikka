mod carry;
mod detail;
mod editor;
mod emblem;
mod filing;
mod history;
mod list;
mod marks;
mod ops;
mod rows;
mod sheet;
mod shelves;
mod vaults;

use std::cell::Cell;
use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use proton_session::ErrorBanner;
use proton_vaults::{
    Draft, Entry, Expansion, FolderAccess, ItemScope, ItemType, Location, Logo, Logos, OpenedItem,
    Shelf, SortKey, Vaults,
};
use rikka_app::prelude::*;
use rikka_proton_cache::{Cache, SINGLETON_ID, Slot};
use rikka_proton_pass::{ItemId, ShareId};
use rikka_ui::{Place, hash_of};
use rikka_widgets::{column, row};

use crate::clients::Clients;
use crate::pane;
use crate::pass::detail::Deed;
use crate::pass::editor::Editor;
use crate::pass::filing::EXPANDED;
use crate::pass::history::History;
use crate::pass::sheet::FolderSheet;
use crate::pass::vaults::VaultForm;
use crate::workspace::{ProductState, Workspace, WorkspaceId};

const TICK: Duration = Duration::from_secs(1);
const TICK_KEY: &str = "pass.tick";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Popup {
    New,
    Sort,
    Deeds,
    Shelf(Location),
}

#[derive(Clone, Debug)]
pub(crate) enum Row {
    All,
    Shelf(Shelf),
    Divider,
    Trash,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Lift {
    index: usize,
    at: Point,
}

#[derive(Debug, State)]
pub(crate) struct Pass {
    clients: Clients,
    workspace_id: WorkspaceId,
    vaults: Vaults,
    logos: Logos,
    access: Option<FolderAccess>,
    expansion: Expansion,
    expanded: Slot<Vec<Location>>,
    lifting: Rc<Cell<Option<Lift>>>,
    visible: Range<usize>,
    chosen: Option<(ShareId, ItemId)>,
    opened: Option<OpenedItem>,
    search: TextDocument,
    seeking: bool,
    revealed: HashSet<String>,
    now: jiff::Timestamp,
    loading: bool,
    started: bool,
    popup: Option<Popup>,
    telling: bool,
    error: ErrorBanner,
    place: Place,
    #[state]
    editor: Option<Editor>,
    #[state]
    form: Option<VaultForm>,
    #[state]
    history: Option<History>,
    #[state]
    sheet: Option<FolderSheet>,
}

impl Pass {
    pub(crate) fn describe(&mut self, clients: Clients) {
        self.clients = clients;
    }

    pub(crate) fn new(clients: Clients, cache: &Cache, workspace_id: WorkspaceId) -> Pass {
        Pass {
            clients,
            workspace_id,
            vaults: Vaults::new(),
            logos: Logos::new(),
            access: None,
            expansion: Expansion::default(),
            expanded: cache.slot(&EXPANDED, SINGLETON_ID),
            lifting: Rc::default(),
            visible: 0..0,
            chosen: None,
            opened: None,
            search: TextDocument::new(""),
            seeking: false,
            revealed: HashSet::new(),
            now: jiff::Timestamp::now(),
            loading: false,
            started: false,
            popup: None,
            telling: false,
            error: ErrorBanner::default(),
            place: Place::default(),
            editor: None,
            form: None,
            history: None,
            sheet: None,
        }
    }

    pub(crate) fn opened(&mut self) {
        self.every_keyed(TICK_KEY, TICK, |vault: &mut Pass| vault.tick());
        if self.started {
            return;
        }
        self.started = true;
        self.recall();
    }

    pub(crate) fn rest(&mut self) {
        cancel(TICK_KEY);
    }

    pub(crate) fn vaults(&self) -> &Vaults {
        &self.vaults
    }

    pub(crate) fn logos(&self) -> &Logos {
        &self.logos
    }

    pub(crate) fn logo_of(&self, share: &ShareId, id: &ItemId) -> Option<&Logo> {
        let domain = self.vaults.entry(share, id)?.domain()?;
        self.logos.get(&domain)
    }

    pub(crate) fn showing(&mut self, visible: Range<usize>) {
        if self.visible != visible {
            self.visible = visible;
            self.want_logos();
        }
        skip_view();
    }

    pub(crate) fn shown(&self) -> Option<&OpenedItem> {
        self.opened.as_ref()
    }

    pub(crate) fn chosen(&self) -> Option<&(ShareId, ItemId)> {
        self.chosen.as_ref()
    }

    pub(crate) fn editor(&self) -> Option<&Editor> {
        self.editor.as_ref()
    }

    pub(crate) fn form(&self) -> Option<&VaultForm> {
        self.form.as_ref()
    }

    pub(crate) fn history(&self) -> Option<&History> {
        self.history.as_ref()
    }

    pub(crate) fn sheet(&self) -> Option<&FolderSheet> {
        self.sheet.as_ref()
    }

    pub(crate) fn lifting(&self) -> &Rc<Cell<Option<Lift>>> {
        &self.lifting
    }

    pub(crate) fn entry_of(&self, share: &ShareId, id: &ItemId) -> Option<&Entry> {
        self.vaults.entry(share, id)
    }

    pub(crate) fn popped(&mut self, popup: Option<Popup>) {
        self.popup = popup;
    }

    pub(crate) fn is_popped(&self, popup: &Popup) -> bool {
        self.popup.as_ref() == Some(popup)
    }

    pub(crate) fn shelf_menu(&self) -> Option<&Location> {
        match &self.popup {
            Some(Popup::Shelf(at)) => Some(at),
            _ => None,
        }
    }

    pub(crate) fn tells_more(&self) -> bool {
        self.telling
    }

    pub(crate) fn tell_more(&mut self) {
        self.telling = !self.telling;
    }

    pub(crate) fn search(&self) -> &TextDocument {
        &self.search
    }

    pub(crate) fn seeking(&self) -> bool {
        self.seeking
    }

    pub(crate) fn seek(&mut self) {
        self.search.select_all();
        self.seeking = true;
    }

    pub(crate) fn sought(&mut self) {
        if !self.seeking {
            skip_view();
            return;
        }
        self.seeking = false;
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.loading
    }

    pub(crate) fn place(&self) -> &Place {
        &self.place
    }

    pub(crate) fn now(&self) -> jiff::Timestamp {
        self.now
    }

    pub(crate) fn is_revealed(&self, key: &str) -> bool {
        self.revealed.contains(key)
    }

    pub(crate) fn reveal_field(&mut self, key: String) {
        if !self.revealed.remove(&key) {
            self.revealed.insert(key);
        }
    }

    pub(crate) fn choose(&mut self, at: Option<Location>) {
        self.vaults.select(at);
        self.close();
        self.want_logos();
    }

    pub(crate) fn show(&mut self, scope: ItemScope) {
        self.vaults.show(scope);
        self.close();
        self.want_logos();
    }

    pub(crate) fn rows(&self) -> Vec<Row> {
        let mut rows = vec![Row::All];
        rows.extend(
            self.vaults
                .shelves(&self.expansion)
                .into_iter()
                .map(Row::Shelf),
        );
        rows.push(Row::Divider);
        rows.push(Row::Trash);
        rows
    }

    pub(crate) fn shelf_at(&self, rows: &[Row]) -> usize {
        if self.vaults.scope() == ItemScope::Trash {
            return rows.len() - 1;
        }
        let Some(chosen) = self.vaults.selected() else {
            return 0;
        };
        let ancestors = self
            .vaults
            .path(chosen)
            .into_iter()
            .rev()
            .map(|folder| folder.location())
            .chain(std::iter::once(Location::vault(chosen.share.clone())));
        std::iter::once(chosen.clone())
            .chain(ancestors)
            .find_map(|at| {
                rows.iter()
                    .position(|row| matches!(row, Row::Shelf(shelf) if shelf.at == at))
            })
            .unwrap_or(0)
    }

    pub(crate) fn shelf_name(&self) -> u64 {
        hash_of((
            self.vaults.selected(),
            self.vaults.scope() == ItemScope::Trash,
        ))
    }

    pub(crate) fn shelve(&mut self, at: usize) {
        match self.rows().into_iter().nth(at) {
            Some(Row::All) => self.choose(None),
            Some(Row::Shelf(shelf)) => self.choose(Some(shelf.at)),
            Some(Row::Trash) => self.show(ItemScope::Trash),
            Some(Row::Divider) | None => skip_view(),
        }
    }

    pub(crate) fn sort(&mut self, sorted: SortKey) {
        self.popup = None;
        self.vaults.sort(sorted);
        self.want_logos();
    }

    pub(crate) fn look(&mut self) {
        let query = self.search.text();
        self.vaults.set_filter(query);
        self.want_logos();
    }

    pub(crate) fn select(&mut self, at: usize) {
        let Some(entry) = self.vaults.shown().get(at).map(Arc::clone) else {
            return;
        };
        if self
            .chosen
            .as_ref()
            .is_some_and(|(share, id)| share == &entry.share && id == &entry.id)
        {
            skip_view();
            return;
        }

        self.close();
        self.chosen = Some((entry.share.clone(), entry.id.clone()));
        self.open(&entry.share, &entry.id);
        self.want_logos();
    }

    pub(crate) fn write(&mut self, item_type: ItemType) {
        let Some(at) = self.where_to() else {
            return;
        };
        self.form = None;
        let share = at.share.clone();
        self.editor = Some(Editor::from_draft(Draft::fresh(at, item_type)));
        if item_type == ItemType::Alias {
            self.ask_choices(share);
        }
    }

    pub(crate) fn spots(&self) -> Vec<(Location, String)> {
        let filing = self.folder_access().allowed;
        let mut spots = Vec::new();
        for vault in self.vaults.vaults().iter().filter(|vault| vault.writable) {
            let at = Location::vault(vault.share.clone());
            spots.push((at, vault.name.clone()));
            let Some(tree) = self.vaults.folders(&vault.share).filter(|_| filing) else {
                continue;
            };
            for (_, folder) in tree.walk() {
                let at = folder.location();
                spots.push((at.clone(), sheet::place(&self.vaults, &at)));
            }
        }
        spots
    }

    pub(crate) fn file_in(&mut self, at: usize) {
        let Some((spot, _)) = self.spots().into_iter().nth(at) else {
            return;
        };
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let share = spot.share.clone();
        if editor.move_to(spot) && editor.needs_choices() {
            self.ask_choices(share);
        }
    }

    pub(crate) fn edit(&mut self) {
        let Some(opened) = self.opened.as_ref() else {
            return;
        };
        self.editor = Some(Editor::from_draft(Draft::from_opened(opened)));
    }

    pub(crate) fn write_vault(&mut self) {
        self.form = Some(VaultForm::fresh());
        self.editor = None;
    }

    pub(crate) fn edit_vault(&mut self, share: &ShareId) {
        self.popup = None;
        let Some(vault) = self.vaults.vault(share) else {
            return;
        };
        self.form = Some(VaultForm::from_vault(vault));
        self.editor = None;
    }

    pub(crate) fn close_vault_form(&mut self) {
        self.form = None;
    }

    pub(crate) fn close_editor(&mut self) {
        self.editor = None;
    }

    pub(crate) fn throw(&mut self) {
        let Some(entry) = self.entry() else {
            return;
        };
        let (share, id) = (entry.share.clone(), entry.id.clone());
        self.vaults
            .set_trashed(&share, std::slice::from_ref(&id), true);
        self.close();
        self.want_logos();
        self.act(entry, false);
    }

    pub(crate) fn restore(&mut self) {
        let Some(entry) = self.entry() else {
            return;
        };
        let (share, id) = (entry.share.clone(), entry.id.clone());
        self.vaults
            .set_trashed(&share, std::slice::from_ref(&id), false);
        self.close();
        self.want_logos();
        self.act(entry, true);
    }

    pub(crate) fn did(&mut self, deed: Deed) {
        self.popup = None;
        match deed {
            Deed::Pin => self.pin(),
            Deed::Move => self.begin_move(),
            Deed::Watch => self.watch(),
            Deed::History => self.show_history(),
            Deed::Trash => self.throw(),
        }
    }

    pub(crate) fn close_history(&mut self) {
        self.history = None;
    }

    fn where_to(&self) -> Option<Location> {
        let writable =
            |share: &ShareId| self.vaults.vault(share).is_some_and(|vault| vault.writable);
        let filing = self.folder_access().allowed;
        self.vaults
            .selected()
            .filter(|at| writable(&at.share))
            .map(|at| match filing {
                true => at.clone(),
                false => Location::vault(at.share.clone()),
            })
            .or_else(|| {
                self.vaults
                    .vaults()
                    .iter()
                    .find(|vault| vault.writable)
                    .map(|vault| Location::vault(vault.share.clone()))
            })
    }

    fn entry(&self) -> Option<Entry> {
        let (share, id) = self.chosen.as_ref()?;
        self.vaults.entry(share, id).cloned()
    }

    fn close(&mut self) {
        self.chosen = None;
        self.opened = None;
        self.editor = None;
        self.history = None;
        self.telling = false;
        self.revealed.clear();
    }

    fn tick(&mut self) {
        match self.opened.as_ref().is_some_and(OpenedItem::has_codes) {
            true => self.now = jiff::Timestamp::now(),
            false => skip_view(),
        }
    }
}

pub(crate) fn view(vault: &Pass) -> impl View {
    let rows = vault.rows();
    let shelf = vault.shelf_at(&rows);

    row! {
        shelves::view(vault, rows, shelf);
        rule_upright();
        column! {
            list::toolbar(vault);
            rule();
            pane::error_banner(&vault.error, |vault: &mut Pass| &mut vault.error);
            list::view(vault, shelf).grow(1.0);
        }
        .width(pane::LISTING)
        .fill_height();
        rule_upright();
        body(vault).grow(1.0).fill_height();
        if vault.is_popped(&Popup::New) {
            list::creations();
        }
        if vault.is_popped(&Popup::Sort) {
            list::sorts(vault.vaults().sorted());
        }
        if vault.is_popped(&Popup::Deeds)
            && let Some(opened) = vault.shown()
        {
            detail::deeds(vault, opened);
        }
        if let Some(at) = vault.shelf_menu() {
            shelves::shelf_menu(vault, at);
        }
        if let Some(shown) = vault.sheet() {
            sheet::view(vault, shown);
        }
    }
    .fill()
    .build()
    .keyed(sheet::STAGE)
}

fn body(vault: &Pass) -> Element {
    let (at, page) = vault.page();
    page_stack(at, content(vault))
        .named(page)
        .grow(1.0)
        .fill_height()
        .build()
}

fn content(vault: &Pass) -> Element {
    if let Some(form) = vault.form() {
        return vaults::view(form);
    }
    if let Some(editor) = vault.editor() {
        let spots = match editor.is_new() {
            true => vault.spots(),
            false => Vec::new(),
        };
        return editor::view(editor, &spots).build();
    }
    if let Some(history) = vault.history() {
        return history::view(history).build();
    }
    match vault.shown() {
        Some(opened) => motion::swap("item", detail::view(vault, opened)),
        None => match vault.is_busy() && vault.chosen().is_some() {
            true => motion::swap("opening", pane::working(tr!("proton.pass.opening"))),
            false => motion::swap(
                "nothing",
                pane::nothing(MaterialSymbol::SHIELD_LOCK, tr!("proton.pass.nothing-open")),
            ),
        },
    }
}

#[derive(Hash)]
enum Page {
    Nothing,
    Item(ShareId, ItemId),
    Editor,
    History,
    Form,
}

impl Pass {
    fn page(&self) -> ((usize, usize), Page) {
        let at = self.chosen.as_ref().and_then(|(share, id)| {
            self.vaults
                .shown()
                .iter()
                .position(|entry| &entry.share == share && &entry.id == id)
        });
        let at = at.map_or(0, |at| at + 1);
        if self.form.is_some() {
            return ((1, 0), Page::Form);
        }
        if self.editor.is_some() {
            return ((1, at), Page::Editor);
        }
        if self.history.is_some() {
            return ((1, at), Page::History);
        }
        match &self.chosen {
            Some((share, id)) => ((0, at), Page::Item(share.clone(), id.clone())),
            None => ((0, 0), Page::Nothing),
        }
    }
}

impl ProductState for Pass {
    fn from_workspace(workspace: &mut Workspace) -> &mut Pass {
        &mut workspace.pass
    }

    fn workspace_id(&self) -> WorkspaceId {
        self.workspace_id
    }
}
