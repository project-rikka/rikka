use std::time::Duration;

use rikka_app::prelude::*;
use rikka_widgets::row;

use crate::tube::Tube;

const SUGGEST_PAUSE: Duration = Duration::from_millis(150);
const SUGGESTION: f32 = 36.0;
const SHOWN: usize = 10;
pub(crate) const WIDTH: f32 = 560.0;

#[derive(Debug)]
pub(crate) struct Search {
    pub(crate) field: TextDocument,
    pub(crate) suggestions: Vec<Suggestion>,
    pub(crate) open: bool,
    pub(crate) highlighted: Option<usize>,
    pub(crate) focused: bool,
    typed: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Suggestion {
    pub(crate) text: String,
    pub(crate) remembered: bool,
}

impl Search {
    pub(crate) fn new() -> Search {
        Search {
            field: TextDocument::new(""),
            suggestions: Vec::new(),
            open: false,
            highlighted: None,
            focused: false,
            typed: 0,
        }
    }

    pub(crate) fn settle(&mut self, query: &str) {
        if self.field.text().trim() != query {
            self.field.set_text(query);
        }
        self.open = false;
        self.highlighted = None;
        self.typed = self.field.revision();
    }
}

impl Tube {
    pub(crate) fn search_typed(&mut self) {
        let revision = self.here_mut().search.field.revision();
        if revision == self.here_mut().search.typed {
            skip_view();
            return;
        }
        self.here_mut().search.typed = revision;
        self.here_mut().search.highlighted = None;
        let query = self.here_mut().search.field.text().trim().to_owned();
        self.here_mut().search.suggestions = self.remembered(&query);
        self.here_mut().search.open =
            !self.here_mut().search.suggestions.is_empty() || !query.is_empty();
        if query.is_empty() {
            cancel("youtube-suggest");
            return;
        }
        after_keyed("youtube-suggest", SUGGEST_PAUSE, move |tube: &mut Tube| {
            let youtube = tube.youtube.clone();
            let asked = query.clone();
            let landing = query.clone();
            spawn_keyed(
                "youtube-suggestions",
                async move { youtube.suggestions(&asked).await },
                move |tube: &mut Tube, found: youtube_api::Result<Vec<String>>| {
                    tube.suggested(&landing, found);
                },
            );
            skip_view();
        });
    }

    fn remembered(&self, query: &str) -> Vec<Suggestion> {
        let folded = query.to_lowercase();
        self.library
            .searches()
            .iter()
            .filter(|known| known.to_lowercase().starts_with(&folded))
            .take(3)
            .map(|known| Suggestion {
                text: known.clone(),
                remembered: true,
            })
            .collect()
    }

    fn suggested(&mut self, query: &str, found: youtube_api::Result<Vec<String>>) {
        if self.here_mut().search.field.text().trim() != query {
            skip_view();
            return;
        }
        let found = match found {
            Ok(found) => found,
            Err(error) => {
                tracing::debug!("no search suggestions: {error}");
                skip_view();
                return;
            }
        };
        let mut suggestions = self.remembered(query);
        for text in found {
            if !suggestions.iter().any(|known| known.text == text) {
                suggestions.push(Suggestion {
                    text,
                    remembered: false,
                });
            }
        }
        suggestions.truncate(SHOWN);
        tracing::debug!(
            query,
            shown = suggestions.len(),
            "search suggestions landed"
        );
        self.here_mut().search.suggestions = suggestions;
        self.here_mut().search.open = !self.here_mut().search.suggestions.is_empty();
    }

    pub(crate) fn search_submit(&mut self) {
        let search = &self.here().search;
        let query = match search.highlighted.and_then(|at| search.suggestions.get(at)) {
            Some(suggestion) => suggestion.text.clone(),
            None => self.here_mut().search.field.text().trim().to_owned(),
        };
        if youtube_api::Target::from_url(&query).is_some() {
            self.here_mut().search.settle("");
            self.open_link(&query);
            return;
        }
        self.search_for(query, None);
    }

    pub(crate) fn pick_suggestion(&mut self, index: usize) {
        if let Some(suggestion) = self.here_mut().search.suggestions.get(index).cloned() {
            self.search_for(suggestion.text, None);
        }
    }

    pub(crate) fn forget_search(&mut self, text: String) {
        self.library.forget_search(&text);
        self.save_library();
        self.here_mut()
            .search
            .suggestions
            .retain(|suggestion| suggestion.text != text);
    }

    pub(crate) fn search_left(&mut self) {
        self.here_mut().search.focused = false;
        self.close_suggestions();
    }

    pub(crate) fn close_suggestions(&mut self) {
        if !self.here_mut().search.open {
            skip_view();
            return;
        }
        self.here_mut().search.open = false;
        self.here_mut().search.highlighted = None;
    }

    pub(crate) fn search_key(&mut self, key: Key, _modifiers: Modifiers) -> bool {
        let count = self.here_mut().search.suggestions.len();
        match key {
            Key::ArrowDown if self.here_mut().search.open && count > 0 => {
                self.here_mut().search.highlighted = Some(
                    self.here_mut()
                        .search
                        .highlighted
                        .map_or(0, |at| (at + 1) % count),
                );
                true
            }
            Key::ArrowUp if self.here_mut().search.open && count > 0 => {
                self.here_mut().search.highlighted = Some(
                    self.here_mut()
                        .search
                        .highlighted
                        .map_or(count - 1, |at| (at + count - 1) % count),
                );
                true
            }
            Key::Escape if self.here_mut().search.open => {
                self.close_suggestions();
                true
            }
            _ => {
                skip_view();
                false
            }
        }
    }
}

pub(crate) fn field(tube: &Tube) -> impl View {
    search_field(&tube.here().search.field)
        .placeholder(tr!("youtube.search.placeholder"))
        .control_size(ControlSize::Small)
        .on_change(|tube: &mut Tube| tube.search_typed())
        .on_submit(|tube: &mut Tube| tube.search_submit())
        .on_blur(|tube: &mut Tube| tube.search_left())
        .claims_focus(tube.here().search.focused)
        .on_key(|tube: &mut Tube, key: Key, modifiers: Modifiers| tube.search_key(key, modifiers))
        .width(WIDTH)
        .shrink(1.0)
        .min_width(160.0)
}

pub(crate) fn suggestions(tube: &Tube) -> Option<Element> {
    if !tube.here().search.open || tube.here().search.suggestions.is_empty() {
        return None;
    }
    let lines: Vec<Element> = tube
        .here()
        .search
        .suggestions
        .iter()
        .enumerate()
        .map(|(index, suggestion)| {
            line(
                index,
                suggestion,
                tube.here().search.highlighted == Some(index),
            )
        })
        .collect();
    Some(
        container(
            container(column_of(lines).width(WIDTH))
                .background(palette().surface)
                .pane()
                .radius(Corner::Panel)
                .border(1.0, palette().outline)
                .clip_content(),
        )
        .align_x(Align::Center)
        .padding(Inset::edges(
            Space::TIGHT,
            Space::NONE,
            Space::NONE,
            Space::NONE,
        ))
        .fill_width()
        .position(0.0, 0.0)
        .transition(emerge())
        .keyed("youtube-suggestions")
        .any(),
    )
}

fn line(index: usize, suggestion: &Suggestion, highlighted: bool) -> Element {
    let symbol = match suggestion.remembered {
        true => MaterialSymbol::HISTORY,
        false => MaterialSymbol::SEARCH,
    };
    let forgotten = suggestion.text.clone();
    container(
        row! {
            icon(symbol).extent(Length::px(18.0)).color(palette().text_muted);
            text(suggestion.text.clone()).label().no_wrap().grow(1.0).min_width(0.0);
            if suggestion.remembered {
                button(text(tr!("youtube.search.forget")).caption())
                    .ghost()
                    .small()
                    .focusless()
                    .on_press(move |tube: &mut Tube| tube.forget_search(forgotten.clone()));
            }
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .fill_width(),
    )
    .padding(Inset::xy(Space::NORMAL, Space::NONE))
    .height(SUGGESTION)
    .background(match highlighted {
        true => palette().selection,
        false => Color::TRANSPARENT,
    })
    .on_press(move |tube: &mut Tube| tube.pick_suggestion(index))
    .focusless()
    .fill_width()
    .any()
}
