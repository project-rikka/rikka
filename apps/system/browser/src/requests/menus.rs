use rikka_app::prelude::*;
use rikka_languages::Language;
use rikka_ui::{IconSource, ImageSource};
use rikka_web::{
    ContextMenu, EditCommand, EngineMenuItem, MenuCommand, MenuMedia, MenuRole, Playback,
};

use crate::command::Command;
use crate::keys;
use crate::requests::{ContextMenuRequest, Mark, TabRequests};
use crate::shell::{Shell, WindowContent, window};
use browser_model::{Placement, TabId};

const QUOTED: usize = 24;
const EDITS: [EditCommand; 7] = [
    EditCommand::Undo,
    EditCommand::Redo,
    EditCommand::Cut,
    EditCommand::Copy,
    EditCommand::Paste,
    EditCommand::PastePlain,
    EditCommand::SelectAll,
];

#[derive(Clone, Debug, PartialEq)]
enum Choice {
    Suggestion(MenuCommand, String),
    NoSuggestions,
    Engine {
        command: MenuCommand,
        role: MenuRole,
        enabled: bool,
        checked: bool,
    },
    Edit(EditCommand),
    LinkInTab(String),
    LinkInSplit(String),
    LinkInPeek(String),
    LinkInWindow(String),
    LinkPrivately(String),
    CopyLink(String),
    ImageInTab(String),
    CopyImageAddress(String),
    MediaInTab(String),
    CopyMediaAddress(String),
    Play,
    Pause,
    Mute(bool),
    Copy(String),
    Search(String),
    Back,
    Forward,
    Reload,
    SavePage,
    ViewSource,
    Translate(Language),
    ShowOriginal,
    Separator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Translation {
    Offer(Language),
    Shown,
}

struct MenuContext<'a> {
    menu: &'a ContextMenu,
    private: bool,
    back: bool,
    forward: bool,
    playing: bool,
    muted: bool,
    translation: Option<Translation>,
}

fn separate(into: &mut Vec<Choice>) {
    if into.last().is_some_and(|last| *last != Choice::Separator) {
        into.push(Choice::Separator);
    }
}

fn of_role(items: &[EngineMenuItem], wanted: MenuRole) -> Option<Choice> {
    items.iter().find_map(|item| match item {
        EngineMenuItem::Command {
            command,
            role: Some(role),
            enabled,
            checked,
            ..
        } if *role == wanted => Some(Choice::Engine {
            command: *command,
            role: wanted,
            enabled: *enabled,
            checked: checked.unwrap_or(false),
        }),
        EngineMenuItem::Submenu { items, .. } => of_role(items, wanted),
        _ => None,
    })
}

fn suggestions(items: &[EngineMenuItem]) -> impl Iterator<Item = Choice> {
    items.iter().filter_map(|item| match item {
        EngineMenuItem::Command {
            command,
            role: Some(MenuRole::Suggestion),
            label,
            ..
        } => Some(Choice::Suggestion(*command, label.clone())),
        _ => None,
    })
}

impl MenuContext<'_> {
    fn roles(&self, roles: &[MenuRole]) -> impl Iterator<Item = Choice> {
        roles
            .iter()
            .filter_map(|role| of_role(&self.menu.items, *role))
    }

    fn spelling(&self, into: &mut Vec<Choice>) {
        let Some(learn) = of_role(&self.menu.items, MenuRole::AddToDictionary) else {
            return;
        };
        into.extend(suggestions(&self.menu.items));
        if into.is_empty() {
            into.push(Choice::NoSuggestions);
        }
        into.push(learn);
        separate(into);
    }

    fn link(&self, into: &mut Vec<Choice>) {
        let Some(link) = &self.menu.link_uri else {
            return;
        };
        into.push(Choice::LinkInTab(link.clone()));
        into.push(Choice::LinkInSplit(link.clone()));
        into.push(Choice::LinkInPeek(link.clone()));
        into.push(Choice::LinkInWindow(link.clone()));
        if !self.private {
            into.push(Choice::LinkPrivately(link.clone()));
        }
        separate(into);
        into.extend(self.roles(&[MenuRole::SaveLink]));
        into.push(Choice::CopyLink(link.clone()));
        separate(into);
    }

    fn media(&self, into: &mut Vec<Choice>) {
        match (self.menu.media, self.menu.source_uri.clone()) {
            (MenuMedia::Image, source) => {
                into.extend(source.clone().map(Choice::ImageInTab));
                into.extend(self.roles(&[MenuRole::SaveImage, MenuRole::CopyImage]));
                into.extend(source.map(Choice::CopyImageAddress));
            }
            (MenuMedia::Canvas, _) => {
                into.extend(self.roles(&[MenuRole::SaveImage, MenuRole::CopyImage]));
            }
            (MenuMedia::Video | MenuMedia::Audio, source) => {
                into.push(match self.playing {
                    true => Choice::Pause,
                    false => Choice::Play,
                });
                into.push(Choice::Mute(!self.muted));
                into.extend(self.roles(&[
                    MenuRole::Loop,
                    MenuRole::Controls,
                    MenuRole::PictureInPicture,
                ]));
                separate(into);
                into.extend(source.clone().map(Choice::MediaInTab));
                into.extend(self.roles(&[MenuRole::SaveMedia]));
                into.extend(source.map(Choice::CopyMediaAddress));
            }
            (MenuMedia::None | MenuMedia::Other, _) => {}
        }
        separate(into);
    }

    fn selection(&self, into: &mut Vec<Choice>) {
        let Some(selected) = self
            .menu
            .selection
            .as_deref()
            .map(str::trim)
            .filter(|selected| !selected.is_empty())
        else {
            return;
        };
        if !self.menu.editable {
            into.push(Choice::Copy(selected.to_owned()));
            into.extend(self.roles(&[MenuRole::CopyLinkToText]));
        }
        into.push(Choice::Search(selected.to_owned()));
        separate(into);
    }

    fn page(&self, into: &mut Vec<Choice>) {
        if self.back {
            into.push(Choice::Back);
        }
        if self.forward {
            into.push(Choice::Forward);
        }
        into.push(Choice::Reload);
        into.extend(self.roles(&[MenuRole::ReloadFrame]));
        separate(into);
        into.push(Choice::SavePage);
        into.push(Choice::ViewSource);
        match self.translation {
            Some(Translation::Offer(target)) => into.push(Choice::Translate(target)),
            Some(Translation::Shown) => into.push(Choice::ShowOriginal),
            None => {}
        }
    }

    fn choices(&self) -> Vec<Choice> {
        let mut into = Vec::new();
        self.spelling(&mut into);
        if self.menu.editable {
            into.extend(EDITS.map(Choice::Edit));
            separate(&mut into);
        }
        self.link(&mut into);
        self.media(&mut into);
        self.selection(&mut into);
        if into.is_empty() {
            self.page(&mut into);
        }
        into
    }
}

fn quoted(selected: &str) -> String {
    let flat: String = selected.split_whitespace().collect::<Vec<_>>().join(" ");
    rikka_format::truncate(&flat, QUOTED).into_owned()
}

fn edit_label(command: EditCommand) -> Label {
    match command {
        EditCommand::Undo => tr!("browser.context.undo"),
        EditCommand::Redo => tr!("browser.context.redo"),
        EditCommand::Cut => tr!("browser.context.cut"),
        EditCommand::Copy => tr!("browser.context.copy"),
        EditCommand::Paste => tr!("browser.context.paste"),
        EditCommand::PastePlain => tr!("browser.context.paste-plain"),
        EditCommand::SelectAll => tr!("browser.context.select-all"),
        EditCommand::Delete => tr!("browser.context.delete"),
    }
}

fn role_label(role: MenuRole) -> Label {
    match role {
        MenuRole::Suggestion => Label::default(),
        MenuRole::AddToDictionary => tr!("browser.context.add-to-dictionary"),
        MenuRole::SaveLink => tr!("browser.context.save-link"),
        MenuRole::SaveImage => tr!("browser.context.save-image"),
        MenuRole::CopyImage => tr!("browser.context.copy-image"),
        MenuRole::SaveMedia => tr!("browser.context.save-media"),
        MenuRole::PictureInPicture => tr!("browser.context.picture-in-picture"),
        MenuRole::Loop => tr!("browser.context.loop"),
        MenuRole::Controls => tr!("browser.context.controls"),
        MenuRole::CopyLinkToText => tr!("browser.context.copy-link-to-text"),
        MenuRole::ReloadFrame => tr!("browser.context.reload-frame"),
        MenuRole::Inspect => tr!("browser.context.inspect"),
    }
}

fn role_symbol(role: MenuRole) -> MaterialSymbol {
    match role {
        MenuRole::Suggestion | MenuRole::AddToDictionary => MaterialSymbol::SPELLCHECK,
        MenuRole::SaveLink | MenuRole::SaveImage | MenuRole::SaveMedia => MaterialSymbol::DOWNLOAD,
        MenuRole::CopyImage => MaterialSymbol::CONTENT_COPY,
        MenuRole::PictureInPicture => MaterialSymbol::PICTURE_IN_PICTURE,
        MenuRole::Loop => MaterialSymbol::REPEAT,
        MenuRole::Controls => MaterialSymbol::TUNE,
        MenuRole::CopyLinkToText => MaterialSymbol::LINK,
        MenuRole::ReloadFrame => MaterialSymbol::REFRESH,
        MenuRole::Inspect => MaterialSymbol::ARROW_SELECTOR_TOOL,
    }
}

fn label(choice: &Choice, engine: &str) -> Label {
    match choice {
        Choice::Suggestion(_, word) => Label::from(word.clone()),
        Choice::NoSuggestions => tr!("browser.context.no-suggestions"),
        Choice::Engine { role, .. } => role_label(*role),
        Choice::Edit(command) => edit_label(*command),
        Choice::LinkInTab(_) => tr!("browser.context.link-in-tab"),
        Choice::LinkInSplit(_) => tr!("browser.context.link-in-split"),
        Choice::LinkInPeek(_) => tr!("browser.context.link-in-peek"),
        Choice::LinkInWindow(_) => tr!("browser.context.link-in-window"),
        Choice::LinkPrivately(_) => tr!("browser.context.link-in-private-window"),
        Choice::CopyLink(_) => tr!("browser.context.copy-link"),
        Choice::ImageInTab(_) => tr!("browser.context.image-in-tab"),
        Choice::CopyImageAddress(_) => tr!("browser.context.copy-image-address"),
        Choice::MediaInTab(_) => tr!("browser.context.media-in-tab"),
        Choice::CopyMediaAddress(_) => tr!("browser.context.copy-media-address"),
        Choice::Play => tr!("browser.context.play"),
        Choice::Pause => tr!("browser.context.pause"),
        Choice::Mute(true) => tr!("browser.context.mute"),
        Choice::Mute(false) => tr!("browser.context.unmute"),
        Choice::Copy(_) => tr!("browser.context.copy"),
        Choice::Search(selected) => tr!(
            "browser.context.search",
            engine = engine,
            text = &quoted(selected)
        ),
        Choice::Back => tr!("browser.context.back"),
        Choice::Forward => tr!("browser.context.forward"),
        Choice::Reload => tr!("browser.context.reload"),
        Choice::SavePage => tr!("browser.context.save-page"),
        Choice::ViewSource => tr!("browser.context.view-source"),
        Choice::Translate(target) => {
            tr!("browser.context.translate", language = target.native_name())
        }
        Choice::ShowOriginal => tr!("browser.context.show-original"),
        Choice::Separator => Label::default(),
    }
}

fn symbol(choice: &Choice) -> Option<MaterialSymbol> {
    Some(match choice {
        Choice::Suggestion(..) | Choice::NoSuggestions => return None,
        Choice::Engine { role, .. } => role_symbol(*role),
        Choice::Edit(EditCommand::Undo) => MaterialSymbol::UNDO,
        Choice::Edit(EditCommand::Redo) => MaterialSymbol::REDO,
        Choice::Edit(EditCommand::Cut) => MaterialSymbol::CONTENT_CUT,
        Choice::Edit(EditCommand::Copy) => MaterialSymbol::CONTENT_COPY,
        Choice::Edit(EditCommand::Paste | EditCommand::PastePlain) => MaterialSymbol::CONTENT_PASTE,
        Choice::Edit(EditCommand::SelectAll) => MaterialSymbol::SELECT_ALL,
        Choice::Edit(EditCommand::Delete) => MaterialSymbol::DELETE,
        Choice::LinkInTab(_) | Choice::ImageInTab(_) | Choice::MediaInTab(_) => MaterialSymbol::TAB,
        Choice::LinkInSplit(_) => MaterialSymbol::SPLITSCREEN_RIGHT,
        Choice::LinkInPeek(_) => MaterialSymbol::PICTURE_IN_PICTURE,
        Choice::LinkInWindow(_) => MaterialSymbol::NEW_WINDOW,
        Choice::LinkPrivately(_) => MaterialSymbol::VISIBILITY_OFF,
        Choice::CopyLink(_) | Choice::CopyImageAddress(_) | Choice::CopyMediaAddress(_) => {
            MaterialSymbol::LINK
        }
        Choice::Play => MaterialSymbol::PLAY_ARROW,
        Choice::Pause => MaterialSymbol::PAUSE,
        Choice::Mute(true) => MaterialSymbol::VOLUME_OFF,
        Choice::Mute(false) => MaterialSymbol::VOLUME_UP,
        Choice::Copy(_) => MaterialSymbol::CONTENT_COPY,
        Choice::Search(_) => MaterialSymbol::SEARCH,
        Choice::Back => MaterialSymbol::ARROW_BACK,
        Choice::Forward => MaterialSymbol::ARROW_FORWARD,
        Choice::Reload => MaterialSymbol::REFRESH,
        Choice::SavePage => MaterialSymbol::PICTURE_AS_PDF,
        Choice::ViewSource => MaterialSymbol::CODE,
        Choice::Translate(_) | Choice::ShowOriginal => MaterialSymbol::TRANSLATE,
        Choice::Separator => return None,
    })
}

fn shortcut(choice: &Choice) -> Option<String> {
    match choice {
        Choice::Back => Some(keys::shortcut(Command::Back)),
        Choice::Forward => Some(keys::shortcut(Command::Forward)),
        Choice::Reload => Some(keys::shortcut(Command::Reload)),
        Choice::SavePage => Some(keys::shortcut(Command::SavePage)),
        Choice::ViewSource => Some(keys::shortcut(Command::ViewSource)),
        _ => None,
    }
}

impl Shell {
    pub(crate) fn context_menu(&mut self, tab: TabId, menu: ContextMenu) {
        let page_services = self.browser().page_services();
        let mut requests = page_services.requests_mut();
        let opened = requests.next_opening();
        requests.edit(tab).pointing = Some(ContextMenuRequest { menu, opened });
    }

    fn take_context_menu(&mut self, tab: TabId) -> Option<ContextMenu> {
        self.browser()
            .page_services()
            .requests_mut()
            .edit_existing(tab)?
            .pointing
            .take()
            .map(|request| request.menu)
    }

    fn chose_in_engine(&mut self, tab: TabId, command: MenuCommand) {
        if let Some(menu) = self.take_context_menu(tab) {
            menu.choose(command);
        }
    }

    fn chose(&mut self, tab: TabId, choice: Choice) {
        if let Choice::Suggestion(command, _) | Choice::Engine { command, .. } = choice {
            self.chose_in_engine(tab, command);
            return;
        }
        let Some(menu) = self.take_context_menu(tab) else {
            return;
        };
        menu.dismiss();
        let Some(view) = self.view_of(tab) else {
            return;
        };
        match choice {
            Choice::Suggestion(..)
            | Choice::Engine { .. }
            | Choice::NoSuggestions
            | Choice::Separator => {}
            Choice::Edit(command) => view.edit(command),
            Choice::LinkInTab(url) => self.open_link_aside(tab, url),
            Choice::ImageInTab(url) | Choice::MediaInTab(url) => self.open_aside(url),
            Choice::LinkInSplit(url) => self.open_in_split(url),
            Choice::LinkInPeek(url) => self.peek(url),
            Choice::LinkInWindow(url) => {
                let private = self.private();
                open_window(window(
                    self.browser(),
                    private,
                    WindowContent::Addresses(vec![url]),
                ));
            }
            Choice::LinkPrivately(url) => {
                open_window(window(
                    self.browser(),
                    true,
                    WindowContent::Addresses(vec![url]),
                ));
            }
            Choice::CopyLink(url)
            | Choice::CopyImageAddress(url)
            | Choice::CopyMediaAddress(url)
            | Choice::Copy(url) => rikka_ui::clipboard::set_text(&url),
            Choice::Play => view.set_playing(true),
            Choice::Pause => view.set_playing(false),
            Choice::Mute(_) => self.toggle_mute(tab),
            Choice::Search(selected) => self.search_for(tab, &selected),
            Choice::Back => self.back(),
            Choice::Forward => self.forward(),
            Choice::Reload => self.reload(false),
            Choice::SavePage => self.save_page(),
            Choice::ViewSource => self.view_source(tab),
            Choice::Translate(_) => self.start_translation(tab),
            Choice::ShowOriginal => self.show_original(tab),
        }
    }

    fn search_for(&mut self, tab: TabId, selected: &str) {
        let url = self.browser().search_url(selected);
        self.browser()
            .edit()
            .open_tab(self.id(), Some(url), Placement::After(tab), true);
        self.changed();
    }
}

fn chosen_item(choice: Choice, tab: TabId, engine: &str) -> MenuItem {
    if choice == Choice::Separator {
        return menu_separator();
    }
    let mut item = menu_item(label(&choice, engine)).enabled(!matches!(
        choice,
        Choice::NoSuggestions | Choice::Engine { enabled: false, .. }
    ));
    if let Some(symbol) = symbol(&choice) {
        item = item.icon(symbol);
    }
    if let Some(keys) = shortcut(&choice) {
        item = item.shortcut(keys);
    }
    if let Choice::Engine { checked: true, .. } = choice {
        item = item.selected(true);
    }
    item.on_press(move |shell: &mut Shell| shell.chose(tab, choice.clone()))
}

fn picture(bytes: &[u8]) -> Option<IconSource> {
    let icon = crate::favicons::decoded(bytes, rikka_image::ColorScheme::Light)?;
    Some(IconSource::Picture(ImageSource::Rgba {
        width: icon.width,
        height: icon.height,
        pixels: icon.rgba,
    }))
}

fn foreign_item(item: &EngineMenuItem, tab: TabId) -> MenuItem {
    let (built, icon) = match item {
        EngineMenuItem::Separator => return menu_separator(),
        EngineMenuItem::Title(title) => return menu_header(title.clone()),
        EngineMenuItem::Command {
            command,
            label,
            enabled,
            checked,
            icon,
            ..
        } => {
            let command = *command;
            let item = menu_item(label.clone())
                .enabled(*enabled)
                .selected(*checked == Some(true))
                .on_press(move |shell: &mut Shell| shell.chose_in_engine(tab, command));
            (item, icon)
        }
        EngineMenuItem::Submenu {
            label, items, icon, ..
        } => {
            let items = items.iter().map(|item| foreign_item(item, tab));
            (menu_item(label.clone()).items(items), icon)
        }
    };
    match icon.as_deref().and_then(picture) {
        Some(icon) => built.icon(icon),
        None => built,
    }
}

pub(crate) fn context_view(
    shell: &Shell,
    tab_requests: &TabRequests,
    tab: TabId,
    mark: Mark,
) -> Option<Element> {
    let ContextMenuRequest { menu, opened } = tab_requests.pointing.as_ref()?;
    let page = shell.view_of(tab)?.page();
    let context = MenuContext {
        menu,
        private: shell.private(),
        back: page.can_go_back,
        forward: page.can_go_forward,
        playing: page.playback == Playback::Playing,
        muted: page.muted,
        translation: translation(shell, tab),
    };
    let engines = shell.browser().search_engines();
    let engine = engines.default_engine().name().to_owned();
    let mut choices = context.choices();
    if choices.last() == Some(&Choice::Separator) {
        choices.pop();
    }
    let mut items: Vec<MenuItem> = choices
        .into_iter()
        .map(|choice| chosen_item(choice, tab, &engine))
        .collect();
    let foreign: Vec<MenuItem> = menu
        .items
        .iter()
        .filter(|item| item.is_foreign())
        .map(|item| foreign_item(item, tab))
        .collect();
    let inspect: Vec<MenuItem> = of_role(&menu.items, MenuRole::Inspect)
        .map(|choice| chosen_item(choice, tab, &engine))
        .into_iter()
        .collect();
    for section in [foreign, inspect] {
        if !section.is_empty() {
            items.push(menu_separator());
            items.extend(section);
        }
    }
    Some(
        rikka_widgets::menu()
            .items(items)
            .on_dismiss(move |shell: &mut Shell| {
                if let Some(menu) = shell.take_context_menu(tab) {
                    menu.dismiss();
                }
            })
            .build()
            .keyed(("rikka-browser-context-menu", *opened))
            .anchored(Anchor::within(mark, menu.at)),
    )
}

fn translation(shell: &Shell, tab: TabId) -> Option<Translation> {
    let web = shell.model().tab(tab).is_some_and(|tab_entry| {
        tab_entry.internal.is_none() && browser_pages::web_site(&tab_entry.address()).is_some()
    });
    if !web {
        return None;
    }
    let browser = shell.browser();
    match browser.translations().tabs().shows_translation(tab) {
        true => Some(Translation::Shown),
        false => Some(Translation::Offer(browser.preferences().translate_to())),
    }
}
