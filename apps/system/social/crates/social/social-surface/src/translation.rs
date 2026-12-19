use std::any::Any;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::convert::Infallible;
use std::fmt;
use std::hash::Hash;
use std::rc::Rc;
use std::sync::Arc;

use rikka_languages::Language;
use rikka_translate::Failure;
use rikka_translators::{Engine, failure_label};
use rikka_types::Color;
use rikka_ui::{
    Align, Element, Fetch, Label, Length, MaterialSymbol, Observers, Space, Styled, TextStyled,
    View, fetch, hash_of, motion, palette, text, tr,
};
use rikka_widgets::{MenuItem, container, icon, menu_item, row_of, spinner};
use social_translate::{
    Client, Decision, Guess, Item, Offer, Passage, Preferences, Translated, same_language,
};

const SHELVES: usize = 64;
const MOST_FINISHED: usize = 2_048;
const GLYPH: f32 = 14.0;

#[derive(Clone)]
pub struct Translations {
    inner: Rc<Inner>,
}

struct Inner {
    preferences: RefCell<Preferences>,
    settings: Observers,
    client: Result<Client, Failure>,
    toggled: RefCell<HashSet<Item>>,
    attempts: RefCell<HashMap<Item, u32>>,
    shelves: Vec<Observers>,
    finished: RefCell<Finished>,
}

#[derive(Default)]
struct Finished {
    results: HashMap<u64, Rc<dyn Any>>,
    order: VecDeque<u64>,
}

impl Finished {
    fn get<M: 'static>(&self, key: u64) -> Option<Arc<Translated<M>>> {
        self.results
            .get(&key)?
            .downcast_ref::<Arc<Translated<M>>>()
            .cloned()
    }

    fn put<M: 'static>(&mut self, key: u64, translated: Arc<Translated<M>>) {
        if self.results.insert(key, Rc::new(translated)).is_none() {
            self.order.push_back(key);
        }
        while self.order.len() > MOST_FINISHED {
            if let Some(oldest) = self.order.pop_front() {
                self.results.remove(&oldest);
            }
        }
    }
}

#[derive(Clone, Debug)]
pub enum Shown<M> {
    Original(Offer),
    Translating,
    Translated(Arc<Translated<M>>),
    Failed(Failure),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Status {
    Offer(Offer),
    Translating,
    Translated(Option<Language>),
    Failed(Failure),
}

impl<M> Shown<M> {
    #[must_use]
    pub fn translated(&self) -> Option<&Translated<M>> {
        match self {
            Shown::Translated(translated) => Some(translated),
            Shown::Original(_) | Shown::Translating | Shown::Failed(_) => None,
        }
    }

    #[must_use]
    pub fn is_original(&self) -> bool {
        matches!(self, Shown::Original(_))
    }

    #[must_use]
    pub fn action(&self) -> Option<Label> {
        match self {
            Shown::Original(Offer::Nothing) => None,
            Shown::Original(Offer::Translate | Offer::ShowTranslation) => {
                Some(tr!("social.translation.translate"))
            }
            Shown::Translating | Shown::Translated(_) | Shown::Failed(_) => {
                Some(tr!("social.translation.show-original"))
            }
        }
    }

    #[must_use]
    pub fn phase(&self) -> u64 {
        hash_of(self.status())
    }

    fn status(&self) -> Status {
        match self {
            Shown::Original(offer) => Status::Offer(*offer),
            Shown::Translating => Status::Translating,
            Shown::Translated(translated) => Status::Translated(translated.source()),
            Shown::Failed(failure) => Status::Failed(*failure),
        }
    }
}

impl Translations {
    #[must_use]
    pub fn open() -> Translations {
        let client = Client::new()
            .inspect_err(|error| tracing::warn!("failed to create translation client: {error}"))
            .map_err(|error| error.failure());
        Translations {
            inner: Rc::new(Inner {
                preferences: RefCell::new(Preferences::open()),
                settings: Observers::new(),
                client,
                toggled: RefCell::default(),
                attempts: RefCell::default(),
                shelves: (0..SHELVES).map(|_| Observers::new()).collect(),
                finished: RefCell::default(),
            }),
        }
    }

    #[must_use]
    pub fn target(&self) -> Option<Language> {
        self.inner.settings.read();
        self.inner.preferences.borrow().target()
    }

    #[must_use]
    pub fn translates_into(&self) -> Language {
        self.inner.settings.read();
        self.inner.preferences.borrow().translates_into()
    }

    pub fn set_target(&self, target: Option<Language>) {
        self.inner.preferences.borrow_mut().set_target(target);
        self.inner.settings.changed();
    }

    #[must_use]
    pub fn engine(&self) -> Engine {
        self.inner.settings.read();
        self.inner.preferences.borrow().engine()
    }

    pub fn set_engine(&self, engine: Engine) {
        self.inner.preferences.borrow_mut().set_engine(engine);
        self.inner.settings.changed();
    }

    #[must_use]
    pub fn automatic(&self, service: &str) -> bool {
        self.inner.settings.read();
        self.inner.preferences.borrow().automatic(service)
    }

    pub fn set_automatic(&self, service: &str, on: bool) {
        self.inner
            .preferences
            .borrow_mut()
            .set_automatic(service, on);
        self.inner.settings.changed();
    }

    pub fn shown<M>(&self, item: &Item, passage: &Passage<M>, guess: Guess) -> Shown<M>
    where
        M: Clone + Hash + Send + Sync + 'static,
    {
        self.shelf(item).read();
        let target = self.translates_into();
        let engine = self.engine();
        let automatic = !item.is_private() && self.automatic(item.service());
        let toggled = self.inner.toggled.borrow().contains(item);
        if let Decision::Original(offer) = Decision::new(guess, target, automatic, toggled) {
            return Shown::Original(offer);
        }
        let attempt = self
            .inner
            .attempts
            .borrow()
            .get(item)
            .copied()
            .unwrap_or_default();
        let key = (item, passage.digest(), engine.id(), target.tag(), attempt);
        let remembered = hash_of(key);
        let quiet = automatic && !toggled;
        if let Some(translated) = self.inner.finished.borrow().get::<M>(remembered) {
            return landed(translated, target, quiet);
        }
        let client = match &self.inner.client {
            Ok(client) => client.clone(),
            Err(failure) => return Shown::Failed(*failure),
        };
        let fetched: Fetch<Result<Arc<Translated<M>>, Failure>> = fetch(key, || {
            let passage = passage.clone();
            async move {
                let translated = client.translate(engine.adapter(), target, passage).await;
                Ok::<_, Infallible>(translated.map(Arc::new))
            }
        });
        match fetched {
            Fetch::Loading => Shown::Translating,
            Fetch::Failed(_) => Shown::Failed(Failure::Service),
            Fetch::Ready(result) => match &*result {
                Ok(translated) => {
                    self.inner
                        .finished
                        .borrow_mut()
                        .put(remembered, Arc::clone(translated));
                    landed(Arc::clone(translated), target, quiet)
                }
                Err(failure) => Shown::Failed(*failure),
            },
        }
    }

    pub fn toggle(&self, item: &Item) {
        motion::reshape();
        {
            let mut toggled = self.inner.toggled.borrow_mut();
            if !toggled.remove(item) {
                toggled.insert(item.clone());
            }
        }
        self.shelf(item).changed();
    }

    pub fn retry(&self, item: &Item) {
        *self
            .inner
            .attempts
            .borrow_mut()
            .entry(item.clone())
            .or_default() += 1;
        self.shelf(item).changed();
    }

    pub fn toggling(&self, item: &Item) -> impl Fn() + Clone + 'static {
        let translations = self.clone();
        let item = item.clone();
        move || translations.toggle(&item)
    }

    #[must_use]
    pub fn plain(&self, item: &Item, said: &str, color: Color) -> Plain {
        let passage: Passage<()> = Passage::plain(said);
        let shown = self.shown(item, &passage, passage.guess());
        Plain {
            text: shown.translated().map_or_else(
                || said.to_owned(),
                |translated| translated.passage().flattened().0,
            ),
            note: self.note(item, &shown).color(color).without_offers().view(),
            menu: self.menu_item(item, &shown),
        }
    }

    #[must_use]
    pub fn menu_item<M>(&self, item: &Item, shown: &Shown<M>) -> Option<MenuItem> {
        Some(
            menu_item(shown.action()?)
                .icon(MaterialSymbol::TRANSLATE)
                .on_press(self.toggling(item)),
        )
    }

    pub fn note<M>(&self, item: &Item, shown: &Shown<M>) -> Note {
        Note {
            translations: self.clone(),
            item: item.clone(),
            status: shown.status(),
            color: None,
            offers: true,
        }
    }

    fn shelf(&self, item: &Item) -> &Observers {
        &self.inner.shelves[(hash_of(item) % SHELVES as u64) as usize]
    }
}

#[derive(Debug)]
pub struct Plain {
    pub text: String,
    pub note: Option<Element>,
    pub menu: Option<MenuItem>,
}

fn landed<M>(translated: Arc<Translated<M>>, target: Language, quiet: bool) -> Shown<M> {
    let unchanged = translated
        .source()
        .is_some_and(|source| same_language(source, target));
    match quiet && unchanged {
        true => Shown::Original(Offer::Nothing),
        false => Shown::Translated(translated),
    }
}

impl fmt::Debug for Translations {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Translations")
            .field("available", &self.inner.client.is_ok())
            .finish_non_exhaustive()
    }
}

#[must_use]
#[derive(Debug)]
pub struct Note {
    translations: Translations,
    item: Item,
    status: Status,
    color: Option<Color>,
    offers: bool,
}

impl Note {
    pub fn color(mut self, color: Color) -> Note {
        self.color = Some(color);
        self
    }

    pub fn without_offers(mut self) -> Note {
        self.offers = false;
        self
    }

    #[must_use]
    pub fn view(self) -> Option<Element> {
        let muted = self.color.unwrap_or(palette().text_muted);
        let link = self.color.unwrap_or(palette().accent);
        let engine = self.translations.engine().label();
        let toggle = self.translations.toggling(&self.item);
        let pieces: Vec<Element> = match self.status {
            Status::Offer(Offer::Nothing) => return None,
            Status::Offer(_) if !self.offers => return None,
            Status::Offer(Offer::Translate) => {
                let target = self.translations.translates_into().native_name();
                vec![
                    glyph(MaterialSymbol::TRANSLATE, link),
                    action(
                        tr!("social.translation.translate-to", language = target),
                        link,
                        toggle,
                    ),
                ]
            }
            Status::Offer(Offer::ShowTranslation) => vec![
                glyph(MaterialSymbol::TRANSLATE, link),
                action(tr!("social.translation.show-translation"), link, toggle),
            ],
            Status::Translating => vec![
                spinner().extent(Length::px(GLYPH)).any(),
                text(tr!("social.translation.translating"))
                    .caption()
                    .color(muted)
                    .any(),
            ],
            Status::Translated(source) => {
                let said = match source {
                    Some(source) => tr!(
                        "social.translation.translated-from",
                        language = source.native_name(),
                        service = engine
                    ),
                    None => tr!("social.translation.translated", service = engine),
                };
                vec![
                    glyph(MaterialSymbol::TRANSLATE, muted),
                    text(said).caption().color(muted).shrink(1.0).any(),
                    text("\u{b7}").caption().color(muted).any(),
                    action(tr!("social.translation.show-original"), link, toggle),
                ]
            }
            Status::Failed(failure) => {
                let translations = self.translations.clone();
                let item = self.item.clone();
                vec![
                    glyph(MaterialSymbol::ERROR, palette().danger),
                    text(tr!(
                        "social.translation.failed",
                        reason = failure_label(failure).as_str()
                    ))
                    .caption()
                    .color(palette().danger)
                    .shrink(1.0)
                    .any(),
                    action(tr!("social.translation.retry"), link, move || {
                        translations.retry(&item)
                    }),
                    action(tr!("social.translation.show-original"), link, toggle),
                ]
            }
        };
        Some(
            row_of(pieces)
                .gap(Space::TIGHT)
                .align_items(Align::Center)
                .any(),
        )
    }
}

fn glyph(symbol: MaterialSymbol, color: Color) -> Element {
    icon(symbol).extent(Length::px(GLYPH)).color(color).any()
}

fn action(label: Label, color: Color, press: impl Fn() + 'static) -> Element {
    container(text(label).caption().semibold().color(color).no_wrap())
        .focusless()
        .on_press(press)
        .any()
}
