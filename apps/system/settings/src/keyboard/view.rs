use rikka_app::prelude::*;
use rikka_ime::InputSource;
use rikka_input::Layout;
use rikka_settings::session::ime::{
    SCREEN_KEYBOARD_IN_TABLET_MODE, SCREEN_KEYBOARD_IN_TABLET_MODE_DEFAULT,
};
use rikka_widgets::{column, row};

use crate::controls::flag_or;
use crate::domain::DomainPage;
use crate::keyboard::addons::Installed;
use crate::keyboard::catalogue;
use crate::keyboard::component::{self, Availability, Keyboard, SourceEdit};
use crate::keyboard::pane::Pane;
use crate::keyboard::shortcuts;
use crate::keyboard::startup::{self, Startup};
use crate::notice::{domain_notice, notice};
use crate::pending::Pending;
use crate::picker::value_picker;
use crate::settings::Settings;

const OFFERS: f32 = 320.0;
const UNREADABLE: &str = "settings-keyboard-unreadable";
const ADDING: &str = "settings-keyboard-adding";
const SOURCES: &str = "settings-keyboard-sources";
const IME_NONE: &str = "settings-keyboard-ime-none";
const IME_CONFIGURE: &str = "settings-keyboard-ime-configure";
const NOTHING: &str = "settings-keyboard-nothing";
const OFFER_LIST: &str = "settings-keyboard-offers";
const STATUS: &str = "settings-keyboard-status";
const STARTUP: &str = "settings-keyboard-startup";
const INSTALL: &str = "settings-keyboard-install";

pub(crate) fn view(keyboard: &Keyboard, pending: &Pending) -> impl View {
    column! {
        panes(keyboard.pane());
        page_stack(
            keyboard.pane().index(),
            match keyboard.pane() {
                Pane::Input => input(keyboard, pending).build(),
                Pane::Shortcuts => shortcuts::view(keyboard.shortcuts(), keyboard.steps()).build(),
            },
        )
        .fill_width();
    }
    .gap(Space::ROOMY)
    .fill_width()
}

fn panes(pane: Pane) -> impl View {
    segmented(pane.index())
        .segments(Pane::ALL.map(Pane::title))
        .on_select(|keyboard: &mut Keyboard, index: usize| keyboard.show(Pane::from_index(index)))
        .fill_width()
}

fn input(keyboard: &Keyboard, pending: &Pending) -> impl View {
    let current = keyboard.sources();
    let installed = Installed::read(pending);
    column! {
        domain_notice(
            keyboard.domain(),
            "settings.keyboard.unavailable",
            "settings.keyboard.refused",
        );
        keyboard.error().map(|reason| {
            notice(
                MaterialSymbol::ERROR,
                palette().danger,
                tr!("settings.keyboard.method-refused", reason = reason),
            )
        });
        keyboard.unreadable().map(|reason| {
            motion::unfold(UNREADABLE, text(reason.to_owned()).label().muted())
        });
        match keyboard.adding() {
            Some(_) => motion::swap(ADDING, adding(keyboard, &current, &installed)),
            None => motion::swap(SOURCES, sources(keyboard, &current, &installed, pending)),
        };
        section(
            tr!("settings.keyboard.screen-keyboard"),
            flag_or(
                keyboard,
                tr!("settings.keyboard.screen-keyboard-in-tablet-mode"),
                SCREEN_KEYBOARD_IN_TABLET_MODE,
                SCREEN_KEYBOARD_IN_TABLET_MODE_DEFAULT,
            ),
        );
    }
    .gap(Space::ROOMY)
    .fill_width()
}

fn sources(
    keyboard: &Keyboard,
    sources: &[InputSource],
    installed: &Installed,
    pending: &Pending,
) -> Element {
    let last = sources.len().saturating_sub(1);
    let startup_row = startup::row(sources);
    let startup_caption = startup_caption(startup::state(sources, pending));
    keyboard.sources_section(section(
        tr!("settings.keyboard.sources"),
        column! {
            for (index, source) in sources.iter().enumerate() {
                motion::unfold(
                    identity(source),
                    row_for(
                        keyboard,
                        source,
                        keyboard.availability(source, installed),
                        startup_caption.clone().filter(|_| startup_row == Some(index)),
                        (index > 0, index < last),
                    ),
                );
            }
            spacer().height(4.0);
            footer(keyboard);
        }
        .gap(Space::TIGHT)
        .fill_width(),
    ))
}

fn footer(keyboard: &Keyboard) -> impl View {
    row! {
        button(
            row! {
                icon(MaterialSymbol::ADD).extent(Length::px(16.0));
                text(tr!("settings.keyboard.add")).label();
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center),
        )
        .secondary()
        .small()
        .on_press(|keyboard: &mut Keyboard| keyboard.open_adding());
        spacer().grow(1.0);
        match keyboard.ime_unavailable() {
            Some(_) => motion::swap(IME_NONE, text(tr!("settings.keyboard.method-none")).caption().muted()),
            None => motion::swap(
                IME_CONFIGURE,
                button(tr!("settings.keyboard.configure"))
                    .ghost()
                    .small()
                    .on_press(|| component::configure(String::new())),
            ),
        }
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .fill_width()
}

fn row_for(
    keyboard: &Keyboard,
    source: &InputSource,
    availability: Availability,
    startup: Option<Label>,
    (raises, lowers): (bool, bool),
) -> impl View {
    let removable = raises || lowers;
    container(
        row! {
            column! {
                text(keyboard.describe(source)).label().no_wrap();
                status(availability).map(|caption| {
                    motion::unfold(STATUS, text(caption).caption().muted())
                });
                startup.map(|caption| motion::unfold(STARTUP, text(caption).caption().muted()));
            }
            .gap(2.0)
            .shrink(1.0);
            spacer();
            matches!(availability, Availability::Missing(Some(_))).then(|| {
                motion::unfold(
                    INSTALL,
                    button(tr!("settings.keyboard.install-method"))
                        .secondary()
                        .small()
                        .on_press(edit(SourceEdit::Install(source.clone()))),
                )
            });
            variants(keyboard.layouts().layout(&source.layout), source);
            keyboard.is_configurable(source).then(|| configure(source.engine.clone()));
            step(MaterialSymbol::ARROW_UPWARD, source, -1, raises);
            step(MaterialSymbol::ARROW_DOWNWARD, source, 1, lowers);
            button(icon(MaterialSymbol::CLOSE))
                .ghost()
                .small()
                .icon_only()
                .enabled(removable)
                .on_press(edit(SourceEdit::Remove(source.clone())));
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center),
    )
    .padding(Space::SNUG)
}

fn status(availability: Availability) -> Option<Label> {
    match availability {
        Availability::Ready => None,
        Availability::Installing => Some(tr!("settings.keyboard.after-apply")),
        Availability::Loading => Some(tr!("settings.keyboard.loading")),
        Availability::Missing(_) => Some(tr!("settings.keyboard.missing")),
    }
}

fn edit(edit: SourceEdit) -> impl Fn(&mut Settings) + 'static {
    move |settings: &mut Settings| settings.edit_sources(edit.clone())
}

fn startup_caption(startup: Startup) -> Option<Label> {
    match startup {
        Startup::Unknown => None,
        Startup::Applied => Some(tr!("settings.keyboard.startup")),
        Startup::AfterApply => Some(tr!("settings.keyboard.startup-after-apply")),
    }
}

fn configure(engine: String) -> impl View {
    button(icon(MaterialSymbol::SETTINGS))
        .ghost()
        .small()
        .icon_only()
        .on_press(move || component::configure(engine.clone()))
        .tooltip(tr!("settings.keyboard.configure-method"))
}

fn step(symbol: MaterialSymbol, source: &InputSource, step: isize, enabled: bool) -> impl View {
    button(icon(symbol))
        .ghost()
        .small()
        .icon_only()
        .enabled(enabled)
        .on_press(edit(SourceEdit::Shift {
            source: source.clone(),
            step,
        }))
}

fn variants(layout: Option<&Layout>, source: &InputSource) -> Option<impl View> {
    let offered: Vec<(String, Label)> = layout?
        .variants
        .iter()
        .map(|variant| {
            (
                variant.name.clone(),
                Label::from(variant.description.as_str()),
            )
        })
        .collect();
    if offered.is_empty() {
        return None;
    }
    let edited = source.clone();
    Some(value_picker(
        tr!("settings.keyboard.plain-layout"),
        offered,
        Some(source.variant.as_str()).filter(|variant| !variant.is_empty()),
        move |settings: &mut Settings, variant: Option<String>| {
            settings.edit_sources(SourceEdit::Variant {
                source: edited.clone(),
                variant,
            });
        },
    ))
}

fn identity(source: &InputSource) -> String {
    format!("{}:{}:{}", source.layout, source.variant, source.engine)
}

fn adding(keyboard: &Keyboard, current: &[InputSource], installed: &Installed) -> impl View {
    let offers = catalogue::offers(keyboard, current, installed);
    let rows = catalogue::rows(keyboard, installed, &offers);
    let query = keyboard.adding().expect("the sheet holds what was typed");

    card(
        column! {
            row! {
                button(icon(MaterialSymbol::ARROW_BACK))
                    .ghost()
                    .icon_only()
                    .on_press(|keyboard: &mut Keyboard| keyboard.close_adding());
                text(tr!("settings.keyboard.add-title")).body().semibold();
                spacer().grow(1.0);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
            search_field(query)
                .placeholder(tr!("settings.keyboard.search"))
                .on_change(|| {})
                .fill_width();
            if offers.is_empty() {
                motion::swap(NOTHING, text(tr!("settings.keyboard.nothing")).label().muted());
            } else {
                motion::swap(
                    OFFER_LIST,
                    list(rows)
                        .selected(None)
                        .control_size(ControlSize::Small)
                        .on_select(move |settings: &mut Settings, index: usize| {
                            if let Some(offer) = offers.get(index).cloned() {
                                settings.edit_sources(SourceEdit::Choose(offer));
                            }
                        })
                        .height(OFFERS)
                        .fill_width(),
                );
            }
        }
        .gap(Space::NORMAL)
        .fill_width(),
    )
}
