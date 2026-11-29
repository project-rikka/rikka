use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, LazyLock};

use rikka_app::prelude::*;
use rikka_ui::{Element, hash_of};
use rikka_widgets::{column, row};

use crate::accounts;
use crate::launcher::{Launcher, Page};
use crate::pictures;
use crate::runs::Activity;

const SIDEBAR: f32 = 240.0;
const DESTINATION: f32 = 40.0;
const RECENT: usize = 6;
const LOGO_SIZE: f32 = 36.0;
const LOGO_RADIUS: f32 = 10.0;
const HEADING: u64 = 1 << 32;
const PAGES: [Page; 4] = [Page::Library, Page::Discover, Page::Skins, Page::Settings];

static LOGO: LazyLock<Arc<[u8]>> =
    LazyLock::new(|| Arc::from(&include_bytes!(env!("RIKKA_LAUNCHER_LOGO"))[..]));

struct Recent {
    id: String,
    name: String,
    picture: Option<PathBuf>,
    activity: Activity,
}

enum Entry {
    Page(Page),
    Heading,
    Recent(Recent),
}

impl Launcher {
    fn entries(&self) -> Vec<Entry> {
        let mut entries: Vec<Entry> = PAGES.into_iter().map(Entry::Page).collect();
        let recent: Vec<Entry> = self
            .instances
            .iter()
            .take(RECENT)
            .map(|instance| {
                Entry::Recent(Recent {
                    id: instance.id.clone(),
                    name: instance.config.name.clone(),
                    picture: instance.icon().map(Path::to_path_buf),
                    activity: self.runs.activity(&instance.id),
                })
            })
            .collect();
        if !recent.is_empty() {
            entries.push(Entry::Heading);
            entries.extend(recent);
        }
        entries
    }

    fn pick_entry(&mut self, at: usize) {
        match self.entries().into_iter().nth(at) {
            Some(Entry::Page(page)) => self.go(page),
            Some(Entry::Recent(recent)) => self.open_instance(recent.id),
            Some(Entry::Heading) | None => {}
        }
    }
}

pub(crate) fn view(launcher: &Launcher) -> impl View {
    let current = match launcher.page {
        Page::Project => Page::Discover,
        Page::Instance => Page::Library,
        page => page,
    };
    let opened = match launcher.page {
        Page::Instance => launcher.selected.as_deref(),
        _ => None,
    };
    let entries: Rc<[Entry]> = launcher.entries().into();
    let selected = entries
        .iter()
        .position(
            |entry| matches!(entry, Entry::Recent(recent) if Some(recent.id.as_str()) == opened),
        )
        .or_else(|| {
            entries
                .iter()
                .position(|entry| matches!(entry, Entry::Page(page) if *page == current))
        });
    let named = Rc::clone(&entries);
    let reached = Rc::clone(&entries);
    column! {
        row! {
            image(ImageSource::Bytes(Arc::clone(&LOGO)))
                .fit(ImageFit::Cover)
                .radius(LOGO_RADIUS)
                .size(Length::px(LOGO_SIZE), Length::px(LOGO_SIZE));
            column! {
                text(tr!("launcher.brand")).label().bold().no_wrap();
                text(tr!("launcher.brand-caption")).caption().muted().no_wrap();
            }
            .gap(Space::HAIR);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .padding(Inset::edges(Space::SNUG, Space::SNUG, Space::ROOMY, Space::SNUG));
        lazy_column(entries.len(), move |slot| match &entries[slot.index] {
            Entry::Page(page) => destination(*page, current),
            Entry::Heading => heading(),
            Entry::Recent(recent) => recent_line(recent),
        })
        .gap(Space::HAIR)
        .selected(selected)
        .lit(true)
        .named(move |at| match &named[at] {
            Entry::Page(page) => *page as u64,
            Entry::Heading => HEADING,
            Entry::Recent(recent) => hash_of(&recent.id),
        })
        .reachable(move |at| !matches!(reached[at], Entry::Heading))
        .activates_on_press(true)
        .on_activate(|launcher: &mut Launcher, at: usize| launcher.pick_entry(at))
        .grow(1.0)
        .fill_width();
        accounts::sidebar_card(launcher);
    }
    .gap(Space::HAIR)
    .padding(Inset::all(Space::NORMAL))
    .width(SIDEBAR)
    .fill_height()
    .background(palette().surface)
}

fn title(page: Page) -> Label {
    match page {
        Page::Library | Page::Instance => tr!("launcher.nav.library"),
        Page::Discover | Page::Project => tr!("launcher.nav.discover"),
        Page::Skins => tr!("launcher.nav.skins"),
        Page::Settings => tr!("launcher.nav.settings"),
    }
}

fn symbol(page: Page) -> MaterialSymbol {
    match page {
        Page::Library | Page::Instance => MaterialSymbol::HOME,
        Page::Discover | Page::Project => MaterialSymbol::EXPLORE,
        Page::Skins => MaterialSymbol::CHECKROOM,
        Page::Settings => MaterialSymbol::SETTINGS,
    }
}

fn heading() -> Element {
    text(tr!("launcher.nav.recent"))
        .caption()
        .muted()
        .semibold()
        .margin(Inset::edges(
            Space::LOOSE,
            Space::SNUG,
            Space::TIGHT,
            Space::SNUG,
        ))
        .any()
}

fn destination(page: Page, current: Page) -> Element {
    let chosen = page == current;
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

fn recent_line(recent: &Recent) -> Element {
    let dot = match recent.activity {
        Activity::Idle => None,
        Activity::Preparing(_) => Some(palette().warning),
        Activity::Running => Some(palette().success),
    };
    container(
        row! {
            pictures::framed(
                recent
                    .picture
                    .as_deref()
                    .map(|path| ImageSource::file(Arc::from(path))),
                MaterialSymbol::SPORTS_ESPORTS,
                24.0,
                6.0,
            );
            text(recent.name.clone()).label().no_wrap().grow(1.0).min_width(0.0);
            dot.map(|tint| {
                container(spacer())
                    .background(tint)
                    .radius(4.0)
                    .size(Length::px(8.0), Length::px(8.0))
            });
        }
        .gap(Space::SNUG)
        .align_items(Align::Center),
    )
    .padding(Inset::xy(Space::NORMAL, Space::TIGHT))
    .radius(Corner::Item)
    .fill_width()
    .any()
}
