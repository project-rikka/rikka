use std::rc::Rc;

use rikka_app::prelude::*;
use rikka_ui::Element;
use rikka_widgets::{column, row};

use crate::manager::{Manager, Page};
use crate::readiness::Summary;

const SIDEBAR: f32 = 232.0;
const DESTINATION: f32 = 40.0;
const PAGES: [Page; 4] = [
    Page::Library,
    Page::Runners,
    Page::Prefixes,
    Page::Preferences,
];

fn current(page: Page) -> Page {
    match page {
        Page::Details | Page::Adding => Page::Library,
        page => page,
    }
}

fn title(page: Page) -> Label {
    match page {
        Page::Library | Page::Details | Page::Adding => tr!("windows.nav.library"),
        Page::Runners => tr!("windows.nav.runners"),
        Page::Prefixes => tr!("windows.nav.prefixes"),
        Page::Preferences => tr!("windows.nav.preferences"),
    }
}

fn symbol(page: Page) -> MaterialSymbol {
    match page {
        Page::Library | Page::Details | Page::Adding => MaterialSymbol::GRID_VIEW,
        Page::Runners => MaterialSymbol::DEPLOYED_CODE,
        Page::Prefixes => MaterialSymbol::FOLDER_MANAGED,
        Page::Preferences => MaterialSymbol::TUNE,
    }
}

pub(crate) fn view(manager: &Manager) -> impl View {
    let shown = current(manager.page);
    let pages: Rc<[Page]> = PAGES.into();
    let named = Rc::clone(&pages);
    let selected = PAGES.iter().position(|page| *page == shown);
    column! {
        row! {
            container(icon(MaterialSymbol::WINDOW).extent(Length::px(22.0)).color(palette().on_accent).filled())
                .center()
                .background(palette().accent)
                .radius(10.0)
                .size(Length::px(36.0), Length::px(36.0));
            column! {
                text(tr!("windows.title")).label().bold().no_wrap();
                text(tr!("windows.brand-caption")).caption().muted().no_wrap();
            }
            .gap(Space::HAIR);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .padding(Inset::edges(Space::SNUG, Space::SNUG, Space::ROOMY, Space::SNUG));
        lazy_column(pages.len(), move |slot| destination(pages[slot.index], shown))
            .gap(Space::HAIR)
            .selected(selected)
            .lit(true)
            .named(move |at| named[at] as u64)
            .activates_on_press(true)
            .on_activate(|manager: &mut Manager, at: usize| {
                if let Some(page) = PAGES.get(at) {
                    manager.go(*page);
                }
            })
            .grow(1.0)
            .fill_width();
        running(manager);
        readiness(manager);
    }
    .gap(Space::SNUG)
    .padding(Inset::all(Space::NORMAL))
    .width(SIDEBAR)
    .fill_height()
    .background(palette().surface)
}

fn destination(page: Page, shown: Page) -> Element {
    let chosen = page == shown;
    let tint = match chosen {
        true => palette().accent,
        false => palette().text,
    };
    let glyph = icon(symbol(page)).extent(Length::px(20.0)).color(tint);
    container(
        row! {
            match chosen {
                true => glyph.filled(),
                false => glyph,
            };
            text(title(page)).label().medium().color(tint).no_wrap();
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center),
    )
    .padding(Inset::xy(Space::NORMAL, Space::SNUG))
    .radius(Corner::Panel)
    .height(DESTINATION)
    .fill_width()
    .any()
}

fn running(manager: &Manager) -> Collapsible {
    let count = manager.sessions.running_apps();
    let shown = (count > 0).then(|| {
        row! {
            container(spacer())
                .background(palette().success)
                .radius(4.0)
                .size(Length::px(8.0), Length::px(8.0));
            text(tr!("windows.nav.running", count = &count.to_string()))
                .caption()
                .muted()
                .odometer(Counting::Value(count as f64));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .padding(Inset::xy(Space::NORMAL, Space::TIGHT))
    });
    collapsible(shown).fill_width()
}

fn readiness(manager: &Manager) -> Element {
    let (symbol, tint, label) = match manager.readiness.summary() {
        Summary::Checking => (
            MaterialSymbol::HOURGLASS_EMPTY,
            palette().text_muted,
            tr!("windows.readiness.checking"),
        ),
        Summary::Ready => (
            MaterialSymbol::VERIFIED_USER,
            palette().success,
            tr!("windows.readiness.ready"),
        ),
        Summary::Issues(count) => (
            MaterialSymbol::HEALTH_AND_SAFETY,
            palette().warning,
            tr!("windows.readiness.issues", count = &count.to_string()),
        ),
        Summary::Unknown => (
            MaterialSymbol::HELP,
            palette().text_muted,
            tr!("windows.readiness.unknown"),
        ),
    };
    button(
        row! {
            icon(symbol).extent(Length::px(18.0)).color(tint);
            motion::swap(label.to_string(), text(label).caption().no_wrap());
        }
        .gap(Space::SNUG)
        .align_items(Align::Center),
    )
    .ghost()
    .on_press(Manager::show_readiness)
    .fill_width()
    .any()
}
