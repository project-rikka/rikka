use std::rc::Rc;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use twitter_core::{Entry, Post, TweetId};

use crate::app::Twitter;
use crate::feeds::FeedKey;
use crate::pages::feed::{self, Surroundings};
use crate::pages::header;
use crate::pictures;
use crate::posts::{self, Joints, focal};

pub(crate) fn view(twitter: &Twitter, tweet: TweetId) -> Element {
    let key = FeedKey::Conversation(tweet);
    let timeline = twitter.feeds().timeline(&key);
    let focal_post: Option<Post> = timeline.and_then(|timeline| timeline.focal.clone());
    let ancestors: Vec<Post> = timeline
        .map(|timeline| {
            timeline
                .page
                .entries
                .iter()
                .take_while(|entry| !entry.mentions_tweet(tweet))
                .filter_map(|entry| match entry {
                    Entry::Post(post) => Some(post.clone()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let lead = focal_post.map(|post| {
        let ancestors = ancestors.clone();
        Rc::new(move || {
            component_with(
                |twitter: &Twitter| twitter,
                Lead {
                    ancestors: ancestors.clone(),
                    focal: post.clone(),
                },
                lead,
            )
        }) as Rc<dyn Fn() -> Element>
    });
    column! {
        header::bar(twitter, tr!("twitter.detail.title"), None);
        rule();
        feed::body(
            twitter,
            key,
            Surroundings {
                lead,
                empty: None,
                after: Some(tweet),
            },
        )
        .grow(1.0)
        .fill_width();
    }
    .fill()
    .any()
}

#[derive(Clone, Debug)]
struct Lead {
    ancestors: Vec<Post>,
    focal: Post,
}

impl PartialEq for Lead {
    fn eq(&self, other: &Lead) -> bool {
        std::sync::Arc::ptr_eq(&self.focal.tweet, &other.focal.tweet)
            && self.ancestors.len() == other.ancestors.len()
            && self
                .ancestors
                .iter()
                .zip(&other.ancestors)
                .all(|(a, b)| std::sync::Arc::ptr_eq(&a.tweet, &b.tweet))
    }
}

fn lead(twitter: &Twitter, lead: &Lead) -> Element {
    let ancestors = lead.ancestors.iter().map(|post| {
        posts::row(
            post,
            Joints {
                above: false,
                below: true,
                rule: false,
            },
        )
    });
    let replying = lead.focal.tweet.clone();
    let prompt = twitter.me().map(|me| {
        container(
            row! {
                pictures::face(me, posts::FACE);
                text(tr!("twitter.detail.reply-prompt")).heading().muted().grow(1.0);
                button(text(tr!("twitter.reply")).label().bold()).primary().on_press({
                    let replying = replying.clone();
                    move |twitter: &mut Twitter| twitter.reply(replying.clone())
                });
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .padding(Inset::all(Space::NORMAL))
            .fill_width(),
        )
        .on_press(move |twitter: &mut Twitter| twitter.reply(replying.clone()))
        .fill_width()
    });
    column! {
        column_of(ancestors).fill_width();
        focal(twitter, &lead.focal);
        prompt;
        rule();
    }
    .fill_width()
    .any()
}
