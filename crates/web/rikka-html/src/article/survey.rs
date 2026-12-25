use crate::document::{Child, Document, Element};
use crate::entities::decode;
use crate::markdown::{conceals, is_skipped};

use super::classes;
use super::links::Links;

const NOISY_ROLES: [&str; 14] = [
    "alertdialog",
    "contentinfo",
    "dialog",
    "listbox",
    "menu",
    "menubar",
    "navigation",
    "progressbar",
    "scrollbar",
    "search",
    "slider",
    "tablist",
    "toolbar",
    "tooltip",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Facts(u16);

impl Facts {
    pub(super) const HIDDEN: Facts = Facts(1);
    pub(super) const LABELLED: Facts = Facts(1 << 1);
    pub(super) const NOISY_ROLE: Facts = Facts(1 << 2);
    pub(super) const MAIN_ROLE: Facts = Facts(1 << 3);
    pub(super) const MUTED: Facts = Facts(1 << 4);
    pub(super) const LINK: Facts = Facts(1 << 5);
    pub(super) const JUMP: Facts = Facts(1 << 6);
    pub(super) const TRANSLATION: Facts = Facts(1 << 7);
    pub(super) const FRAGMENT: Facts = Facts(1 << 8);
    pub(crate) const STYLED: Facts = Facts(1 << 9);

    pub(crate) fn has(self, wanted: Facts) -> bool {
        self.0 & wanted.0 != 0
    }

    fn add(&mut self, more: Facts) {
        self.0 |= more.0;
    }

    fn of(element: Element<'_>, links: &Links<'_>) -> Facts {
        let mut facts = Facts::default();
        let is_link = element.name() == "a";
        for (name, value) in element.attributes() {
            let is = |wanted: &str| name.eq_ignore_ascii_case(wanted);
            match name.len() {
                2 | 5 if (is("id") || is("class")) && classes::are_noise(value) => {
                    facts.add(Facts::LABELLED);
                }
                4 if is_link && is("href") => {
                    facts.add(Facts::LINK);
                    if value.contains('#') {
                        facts.add(Facts::FRAGMENT);
                        if links.is_jump(value) {
                            facts.add(Facts::JUMP);
                        }
                    }
                }
                4 if is("role") && value == "main" => facts.add(Facts::MAIN_ROLE),
                4 if is("role") && NOISY_ROLES.contains(&value) => facts.add(Facts::NOISY_ROLE),
                5 if is("style") => {
                    facts.add(Facts::STYLED);
                    if conceals(&decode(value)) {
                        facts.add(Facts::HIDDEN);
                    }
                }
                6 if is("hidden") => facts.add(Facts::HIDDEN),
                8 if is_link && is("hreflang") => facts.add(Facts::TRANSLATION),
                11 if is("aria-hidden") && value == "true" => facts.add(Facts::MUTED),
                _ => {}
            }
        }
        facts
    }
}

pub(super) fn survey(document: &Document<'_>, links: &Links<'_>) -> Vec<Facts> {
    let mut facts = vec![Facts::default(); document.len()];
    let mut index = 1;
    while index < document.len() {
        let Some(Child::Element(element)) = document.node(index) else {
            index += 1;
            continue;
        };
        if is_skipped(element) {
            facts[index] = Facts::HIDDEN;
            index = element.end();
            continue;
        }
        facts[index] = Facts::of(element, links);
        index = match facts[index].has(Facts::HIDDEN) {
            true => element.end(),
            false => index + 1,
        };
    }
    facts
}
