use rikka_app::prelude::*;
use rikka_ime::{Engine, InputSource};
use rikka_input::Layout;
use rikka_nix::input::{ADDONS, Addon};

use crate::keyboard::addons::{self, Install, Installed};
use crate::keyboard::component::{Keyboard, SourceEdit};
use crate::settings::Settings;

const METHODS: &str = "settings.keyboard.methods";
const LAYOUTS: &str = "settings.keyboard.layouts";
const MORE: &str = "settings.keyboard.install";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Offer {
    Heading(&'static str),
    Engine(String),
    Addon(&'static Addon),
    Layout(String),
    Collection(&'static Addon),
}

pub(crate) fn offers(
    keyboard: &Keyboard,
    current: &[InputSource],
    installed: &Installed,
) -> Vec<Offer> {
    let query = keyboard.query().to_lowercase();
    let managed = installed.is_managed();
    let mut offers = Vec::new();

    let running = keyboard
        .engines()
        .iter()
        .filter(|engine| !engine.is_plain())
        .filter(|engine| !is_listed(current, &engine.id))
        .filter(|engine| names(engine).iter().any(|name| matches(name, &query)))
        .map(|engine| Offer::Engine(engine.id.clone()));
    let installable = ADDONS
        .iter()
        .filter(|_| managed)
        .filter(|addon| {
            addon.method.as_ref().is_some_and(|method| {
                keyboard.engine(method.id).is_none() && !is_listed(current, method.id)
            })
        })
        .filter(|addon| addon_matches(addon, &query))
        .map(Offer::Addon);
    extend(&mut offers, METHODS, running.chain(installable));

    let layouts = keyboard
        .layouts()
        .all()
        .iter()
        .filter(|layout| !has_plain_layout(current, layout))
        .filter(|layout| matches(&layout.description, &query) || matches(&layout.name, &query))
        .map(|layout| Offer::Layout(layout.name.clone()));
    extend(&mut offers, LAYOUTS, layouts);

    let collections = ADDONS
        .iter()
        .filter(|_| managed)
        .filter(|addon| addon.method.is_none())
        .filter(|addon| installed.install(addon) != Install::Saved)
        .filter(|addon| addon_matches(addon, &query))
        .map(Offer::Collection);
    extend(&mut offers, MORE, collections);

    offers
}

pub(crate) fn rows(keyboard: &Keyboard, installed: &Installed, offers: &[Offer]) -> Vec<ListItem> {
    offers
        .iter()
        .map(|offer| row(keyboard, installed, offer))
        .collect()
}

fn row(keyboard: &Keyboard, installed: &Installed, offer: &Offer) -> ListItem {
    match offer {
        Offer::Heading(title) => list_header(Label::translated(title)),
        Offer::Engine(id) => engine_row(keyboard, id),
        Offer::Addon(addon) => addon_row(installed, addon),
        Offer::Layout(name) => layout_row(keyboard, name),
        Offer::Collection(addon) => collection_row(installed, addon),
    }
}

fn engine_row(keyboard: &Keyboard, id: &str) -> ListItem {
    let Some(engine) = keyboard.engine(id) else {
        return list_item(id);
    };
    let row = list_item(engine.name.as_str());
    match language_name(engine) {
        Some(language) => row.secondary(language),
        None => row,
    }
}

fn addon_row(installed: &Installed, addon: &Addon) -> ListItem {
    let row = list_item(addons::label(addon));
    match installed.install(addon) {
        Install::Saved => row,
        Install::Absent | Install::Staged => row.trailing(tr!("settings.keyboard.after-apply")),
    }
}

fn layout_row(keyboard: &Keyboard, name: &str) -> ListItem {
    let described = keyboard
        .layouts()
        .layout(name)
        .map(|layout| layout.description.clone())
        .unwrap_or_else(|| name.to_owned());
    list_item(described).secondary(name)
}

fn collection_row(installed: &Installed, addon: &'static Addon) -> ListItem {
    let staged = installed.install(addon) == Install::Staged;
    let row = list_item(addons::label(addon)).check(staged).on_check(
        move |settings: &mut Settings, _: bool| {
            settings.edit_sources(SourceEdit::Choose(Offer::Collection(addon)));
        },
    );
    match staged {
        true => row.trailing(tr!("settings.keyboard.after-apply")),
        false => row,
    }
}

fn extend(offers: &mut Vec<Offer>, heading: &'static str, group: impl Iterator<Item = Offer>) {
    for (nth, offer) in group.enumerate() {
        if nth == 0 {
            offers.push(Offer::Heading(heading));
        }
        offers.push(offer);
    }
}

fn names(engine: &Engine) -> [&str; 3] {
    [
        engine.name.as_str(),
        engine.native_name.as_str(),
        engine.language.as_str(),
    ]
}

fn addon_matches(addon: &Addon, query: &str) -> bool {
    matches(addons::label(addon).as_ref(), query)
        || matches(addon.title, query)
        || addon
            .method
            .as_ref()
            .is_some_and(|method| matches(method.name, query))
}

fn language_name(engine: &Engine) -> Option<String> {
    [&engine.native_name, &engine.language]
        .into_iter()
        .find(|name| !name.is_empty())
        .cloned()
}

fn is_listed(sources: &[InputSource], engine: &str) -> bool {
    sources.iter().any(|source| source.engine == engine)
}

fn has_plain_layout(sources: &[InputSource], layout: &Layout) -> bool {
    sources.iter().any(|source| {
        source.is_plain() && source.variant.is_empty() && source.layout == layout.name
    })
}

fn matches(name: &str, query: &str) -> bool {
    query.is_empty() || name.to_lowercase().contains(query)
}
