use std::ops::Range;

use rikka_app::prelude::*;
use rikka_languages::Language;
use rikka_ui::FontStyle;
use rikka_widgets::column;
use social_translate::{Guess, Item, Passage, Role};
use twitter_core::{Mark, Rich, Span, Tweet, TweetId};

use crate::app::Twitter;
use crate::app::surface::SERVICE;
use crate::brand;

const LEADING: f32 = 1.35;
const WORDLESS: [&str; 7] = ["zxx", "qme", "qam", "qct", "qht", "qst", "art"];

pub(crate) fn post(twitter: &Twitter, tweet: &Tweet, size: f32) -> Element {
    let translations = &twitter.translations;
    let item = Item::new(SERVICE.slug, "post", tweet.id.get());
    let passage = Passage::from_spans(
        tweet.text.text(),
        tweet.text.spans().iter().map(|span| {
            let role = match span.mark {
                Mark::Bold | Mark::Italic => Role::Style(span.mark.clone()),
                _ => Role::Keep(span.mark.clone()),
            };
            (span.range.clone(), role)
        }),
    );
    let guess = match tweet.lang.as_deref() {
        Some(code) if WORDLESS.contains(&code) => Guess::Wordless,
        Some(code) => Language::lookup(code).map_or_else(|| passage.guess(), Guess::Written),
        None => passage.guess(),
    };
    let shown = translations.shown(&item, &passage, guess);
    let body = match shown.translated() {
        Some(translated) => {
            let (text, spans) = translated.passage().flattened();
            let spans = spans
                .into_iter()
                .map(|(range, mark)| Span { range, mark })
                .collect();
            rich(&Rich::new(text, spans), size, tweet.id.get())
        }
        None => rich(&tweet.text, size, tweet.id.get()),
    };
    column! {
        body;
        translations.note(&item, &shown).view();
    }
    .gap(Space::TIGHT)
    .fill_width()
    .any()
}

#[derive(Clone, Debug)]
enum Target {
    Profile(String),
    Search(String),
    Tweet(TweetId),
    Url(String),
}

pub(crate) fn rich(content: &Rich, size: f32, subject: u64) -> Element {
    let mut spans = Vec::new();
    let mut ranges: Vec<Range<usize>> = Vec::new();
    let mut targets = Vec::new();
    for span in content.spans() {
        let mut styled = TextSpan::new(span.range.clone());
        let target = match &span.mark {
            Mark::Bold => {
                spans.push(styled.weight(font::BOLD));
                continue;
            }
            Mark::Italic => {
                spans.push(styled.style(FontStyle::Italic));
                continue;
            }
            Mark::Mention { handle, .. } => Target::Profile(handle.clone()),
            Mark::Hashtag(tag) => Target::Search(format!("#{tag}")),
            Mark::Cashtag(tag) => Target::Search(format!("${tag}")),
            Mark::Link { url, .. } => match tweet_link(url) {
                Some(tweet) => Target::Tweet(tweet),
                None => Target::Url(url.clone()),
            },
        };
        styled = styled.color(brand::accent());
        spans.push(styled);
        ranges.push(span.range.clone());
        targets.push(target);
    }
    let mut run = rich_text(content.text().to_owned())
        .spans(spans)
        .text_size(size)
        .line_height((size * LEADING).round())
        .selectable(("twitter-text", subject));
    if !ranges.is_empty() {
        run = run
            .links(ranges)
            .on_link(
                move |twitter: &mut Twitter, index: usize| match targets.get(index) {
                    Some(Target::Profile(handle)) => twitter.open_profile(handle.clone()),
                    Some(Target::Search(query)) => twitter.open_search(query.clone()),
                    Some(Target::Tweet(tweet)) => twitter.open_tweet(*tweet),
                    Some(Target::Url(url)) => twitter.follow_url(url.clone()),
                    None => {}
                },
            );
    }
    run.fill_width().any()
}

fn tweet_link(url: &str) -> Option<TweetId> {
    let rest = url
        .strip_prefix("https://x.com/")
        .or_else(|| url.strip_prefix("https://twitter.com/"))?;
    let mut parts = rest.split('/');
    let _handle = parts.next()?;
    (parts.next()? == "status").then_some(())?;
    parts
        .next()?
        .split(['?', '#'])
        .next()?
        .parse()
        .ok()
        .map(TweetId::new)
}
