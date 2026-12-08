use installer_core::{KEYBOARDS, Topic, offered_input_methods};
use rikka_app::prelude::*;
use rikka_fuzzy::Needle;
use rikka_widgets::{column, row};

use crate::installer::Installer;
use crate::view::fields;
use crate::wording;

const KEYBOARD_WIDTH: f32 = 300.0;

pub(super) fn page(installer: &Installer) -> impl View {
    column! {
        keyboard(installer);
        timezone(installer).grow(1.0).fill_width();
        messages(installer);
    }
    .gap(Space::ROOMY)
    .fill()
}

fn keyboard(installer: &Installer) -> impl View {
    let answers = installer.answers();
    let selected = KEYBOARDS
        .iter()
        .position(|keyboard| keyboard == answers.keyboard);
    let chosen: Vec<&str> = answers.input_methods().map(|addon| addon.package).collect();
    let methods: Vec<Element> = offered_input_methods()
        .enumerate()
        .map(|(index, addon)| {
            checkbox(chosen.contains(&addon.package))
                .label(text(addon.title))
                .on_toggle(move |installer: &mut Installer, on: bool| {
                    installer.choose_input_method(index, on);
                })
                .build()
        })
        .collect();
    let detail = match answers.keyboard.is_latin() {
        true => tr!("installer.region.latin"),
        false => tr!("installer.region.native", keyboard = answers.keyboard.label),
    };
    column! {
        fields::labeled(
            tr!("installer.region.keyboard"),
            row! {
                combo(selected)
                    .options(KEYBOARDS.iter().map(|keyboard| keyboard.label))
                    .on_select(Installer::choose_keyboard)
                    .width(Length::px(KEYBOARD_WIDTH));
                text_field(&installer.forms().typing)
                    .placeholder(tr!("installer.region.try"))
                    .on_change(|| {})
                    .grow(1.0);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width(),
            None,
        )
        .fill_width();
        text(detail).caption().muted();
        collapsible(installer.keyboard_trouble().map(|trouble| {
            fields::notice(
                MaterialSymbol::WARNING,
                palette().warning,
                tr!("installer.region.keyboard-trouble", reason = trouble),
            )
        }))
        .fill_width();
        (!methods.is_empty()).then(|| {
            fields::labeled(
                tr!("installer.region.input-methods"),
                row_of(methods).gap(Space::NORMAL).wrap_items(),
                None,
            )
            .fill_width()
        });
    }
    .gap(Space::SNUG)
    .fill_width()
}

fn timezone(installer: &Installer) -> rikka_widgets::Flex {
    let query = installer.forms().zone_query.text();
    let current = &installer.answers().timezone;
    let timezones = installer.timezones();
    let shown: Vec<usize> = match query.trim().is_empty() {
        true => (0..timezones.len()).collect(),
        false => {
            let needle = Needle::new(&query);
            let scored = timezones
                .iter()
                .enumerate()
                .filter_map(|(index, zone)| needle.score(zone).map(|score| (score, index)));
            rikka_fuzzy::ranked(scored)
                .into_iter()
                .map(|(_, index)| index)
                .collect()
        }
    };
    let selected = shown.iter().position(|&index| timezones[index] == *current);
    let rows: Vec<ListItem> = shown
        .iter()
        .map(|&index| list_item(wording::zone(&timezones[index])))
        .collect();
    let zones_list = list(rows)
        .selected(selected)
        .reveals(selected)
        .on_select(move |installer: &mut Installer, row: usize| {
            let zone = shown
                .get(row)
                .and_then(|&index| installer.timezones().get(index))
                .cloned();
            if let Some(zone) = zone {
                installer.choose_timezone(zone);
            }
        })
        .grow(1.0)
        .fill_width();
    fields::labeled(
        tr!("installer.region.timezone", zone = &wording::zone(current)),
        column! {
            search_field(&installer.forms().zone_query)
                .placeholder(tr!("installer.region.search-zone"))
                .on_change(|| {})
                .fill_width();
            zones_list;
        }
        .gap(Space::SNUG)
        .grow(1.0)
        .fill_width(),
        fields::problem(installer, Topic::Timezone),
    )
}

fn messages(installer: &Installer) -> impl View {
    let answers = installer.answers();
    collapsible((!answers.locale.english).then(|| {
        fields::toggle(
            tr!("installer.region.english"),
            Some(tr!("installer.region.english-detail")),
            answers.english_messages,
            Installer::english_messages,
        )
    }))
    .fill_width()
}
