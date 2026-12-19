mod view;

use std::path::PathBuf;
use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse, Filter};
use twitter_client::{Feed, Upload};
use twitter_core::{
    Attachment, Draft, MEDIA_LIMIT, POLL_CHOICES, PollDraft, Post, ReplyAudience, Tweet,
};

use crate::app::Twitter;
use crate::feeds::FeedKey;

pub(crate) use view::{inline, view};

const SEND: &str = "twitter-compose-send";
const PROGRESS: &str = "twitter-compose-progress";
const MEDIA_TYPES: [&str; 6] = [
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "video/mp4",
    "video/quicktime",
];
pub(crate) const POLL_LENGTHS: [u32; 5] = [60, 6 * 60, 24 * 60, 3 * 24 * 60, 7 * 24 * 60];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Spot {
    Home,
    Sheet,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Picked {
    pub(crate) path: PathBuf,
    pub(crate) video: bool,
}

#[derive(State)]
pub(crate) struct Composers {
    sheet_open: Tracked<bool>,
    #[state]
    home: Composer,
    #[state]
    sheet: Composer,
}

impl Composers {
    pub(crate) fn new() -> Composers {
        Composers {
            sheet_open: Tracked::new(false),
            home: Composer::new(),
            sheet: Composer::new(),
        }
    }

    pub(crate) fn is_sheet_open(&self) -> bool {
        *self.sheet_open
    }

    pub(crate) fn get(&self, spot: Spot) -> &Composer {
        match spot {
            Spot::Home => &self.home,
            Spot::Sheet => &self.sheet,
        }
    }

    fn get_mut(&mut self, spot: Spot) -> &mut Composer {
        match spot {
            Spot::Home => &mut self.home,
            Spot::Sheet => &mut self.sheet,
        }
    }
}

impl std::fmt::Debug for Composers {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Composers")
            .field("sheet_open", &*self.sheet_open)
            .field("home", &self.home)
            .field("sheet", &self.sheet)
            .finish()
    }
}

#[derive(State)]
pub(crate) struct Composer {
    #[untracked]
    draft: TextDocument,
    length: Tracked<usize>,
    reply_to: Tracked<Option<Arc<Tweet>>>,
    quote: Tracked<Option<Arc<Tweet>>>,
    media: Tracked<Vec<Picked>>,
    #[untracked]
    alts: Vec<TextDocument>,
    poll: Tracked<bool>,
    #[untracked]
    choices: Vec<TextDocument>,
    choice_count: Tracked<usize>,
    poll_minutes: Tracked<u32>,
    audience: Tracked<ReplyAudience>,
    sending: Tracked<bool>,
    progress: Tracked<Option<Upload>>,
    error_message: Tracked<Option<String>>,
}

impl Composer {
    fn new() -> Composer {
        Composer {
            draft: TextDocument::new(""),
            length: Tracked::new(0),
            reply_to: Tracked::new(None),
            quote: Tracked::new(None),
            media: Tracked::new(Vec::new()),
            alts: Vec::new(),
            poll: Tracked::new(false),
            choices: (0..*POLL_CHOICES.end())
                .map(|_| TextDocument::new(""))
                .collect(),
            choice_count: Tracked::new(*POLL_CHOICES.start()),
            poll_minutes: Tracked::new(POLL_LENGTHS[2]),
            audience: Tracked::new(ReplyAudience::Everyone),
            sending: Tracked::new(false),
            progress: Tracked::new(None),
            error_message: Tracked::new(None),
        }
    }

    pub(crate) fn draft(&self) -> &TextDocument {
        &self.draft
    }

    pub(crate) fn length(&self) -> usize {
        *self.length
    }

    pub(crate) fn reply_to(&self) -> Option<&Arc<Tweet>> {
        self.reply_to.as_ref()
    }

    pub(crate) fn quote(&self) -> Option<&Arc<Tweet>> {
        self.quote.as_ref()
    }

    pub(crate) fn media(&self) -> &[Picked] {
        &self.media
    }

    pub(crate) fn alt(&self, index: usize) -> Option<&TextDocument> {
        self.alts.get(index)
    }

    pub(crate) fn has_poll(&self) -> bool {
        *self.poll
    }

    pub(crate) fn choices(&self) -> &[TextDocument] {
        &self.choices[..*self.choice_count]
    }

    pub(crate) fn poll_minutes(&self) -> u32 {
        *self.poll_minutes
    }

    pub(crate) fn audience(&self) -> ReplyAudience {
        *self.audience
    }

    pub(crate) fn is_sending(&self) -> bool {
        *self.sending
    }

    pub(crate) fn is_blank(&self) -> bool {
        *self.length == 0 && self.media.is_empty() && !*self.poll
    }

    pub(crate) fn progress(&self) -> Option<Upload> {
        *self.progress
    }

    pub(crate) fn error_message(&self) -> Option<&str> {
        self.error_message.as_deref()
    }

    fn typed(&mut self) {
        let length = twitter_core::weighted_length(&self.draft.text());
        if length != *self.length {
            self.length.set(length);
        }
    }

    pub(crate) fn draft_value(&self) -> Draft {
        Draft {
            text: self.draft.text(),
            reply_to: self.reply_to.as_ref().map(|tweet| tweet.id),
            quote: self.quote.as_ref().map(|tweet| tweet.url()),
            media: self
                .media
                .iter()
                .zip(&self.alts)
                .map(|(picked, alt)| Attachment {
                    path: picked.path.clone(),
                    alt: alt.text(),
                    uploaded: None,
                })
                .collect(),
            poll: self.poll.then(|| PollDraft {
                choices: self.choices().iter().map(TextDocument::text).collect(),
                minutes: *self.poll_minutes,
            }),
            audience: *self.audience,
        }
    }

    pub(crate) fn can_attach(&self) -> bool {
        !*self.poll
            && self.media.len() < MEDIA_LIMIT
            && !self.media.iter().any(|picked| picked.video)
    }

    fn attach(&mut self, picked: Vec<PathBuf>) {
        for path in picked {
            if !self.can_attach() {
                break;
            }
            let mime = mime_guess::from_path(&path).first_raw().unwrap_or_default();
            let video = mime.starts_with("video/") || mime == "image/gif";
            if video && !self.media.is_empty() {
                continue;
            }
            self.media.push(Picked { path, video });
            self.alts.push(TextDocument::new(""));
        }
    }

    fn detach(&mut self, index: usize) {
        if index < self.media.len() {
            self.media.remove(index);
            self.alts.remove(index);
        }
    }

    fn toggle_poll(&mut self) {
        let shown = !*self.poll;
        if shown && !self.media.is_empty() {
            return;
        }
        self.poll.set(shown);
    }

    fn add_choice(&mut self) {
        if *self.choice_count < *POLL_CHOICES.end() {
            *self.choice_count += 1;
        }
    }

    fn set_poll_minutes(&mut self, minutes: u32) {
        self.poll_minutes.set(minutes);
    }

    fn set_audience(&mut self, audience: ReplyAudience) {
        self.audience.set(audience);
    }

    fn reset(&mut self) {
        self.draft.clear();
        self.length.set(0);
        self.reply_to.set(None);
        self.quote.set(None);
        self.media.set(Vec::new());
        self.alts.clear();
        self.poll.set(false);
        for choice in &self.choices {
            choice.clear();
        }
        self.choice_count.set(*POLL_CHOICES.start());
        self.audience.set(ReplyAudience::Everyone);
        self.sending.set(false);
        self.progress.set(None);
        self.error_message.set(None);
    }
}

impl std::fmt::Debug for Composer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Composer")
            .field("sending", &*self.sending)
            .finish_non_exhaustive()
    }
}

impl Twitter {
    pub(crate) fn composers(&self) -> &Composers {
        &self.here().composers
    }

    pub(crate) fn composer(&self, spot: Spot) -> &Composer {
        self.composers().get(spot)
    }

    fn composer_mut(&mut self, spot: Spot) -> &mut Composer {
        self.here_mut().composers.get_mut(spot)
    }

    pub(crate) fn compose(&mut self) {
        self.close_overlays();
        let sheet = self.composer_mut(Spot::Sheet);
        if !sheet.is_sending() {
            sheet.reset();
        }
        self.here_mut().composers.sheet_open.set(true);
    }

    pub(crate) fn compose_with(&mut self, text: &str) {
        self.compose();
        let sheet = self.composer_mut(Spot::Sheet);
        sheet.draft.set_text(text);
        sheet.typed();
    }

    pub(crate) fn reply(&mut self, tweet: Arc<Tweet>) {
        self.compose();
        self.composer_mut(Spot::Sheet).reply_to.set(Some(tweet));
    }

    pub(crate) fn quote(&mut self, tweet: Arc<Tweet>) {
        if !tweet.can_repost(self.me().map(|me| me.id)) {
            return;
        }
        self.compose();
        self.composer_mut(Spot::Sheet).quote.set(Some(tweet));
    }

    pub(crate) fn post_limit(&self) -> usize {
        let verified = self
            .me()
            .is_some_and(|me| me.verification != twitter_core::Verification::None);
        if verified {
            twitter_core::LONG_POST_LIMIT
        } else {
            twitter_core::POST_LIMIT
        }
    }

    pub(crate) fn close_composer(&mut self) {
        if self.composer(Spot::Sheet).is_sending() {
            return;
        }
        self.here_mut().composers.sheet_open.set(false);
    }

    pub(crate) fn composer_reset(&mut self) {
        for spot in [Spot::Home, Spot::Sheet] {
            cancel((SEND, spot));
            cancel((PROGRESS, spot));
            self.composer_mut(spot).reset();
        }
        self.here_mut().composers.sheet_open.set(false);
    }

    fn pick_media(&mut self, spot: Spot) {
        let parent = window_identifier();
        spawn_blocking(
            move || {
                let filter = MEDIA_TYPES.iter().fold(
                    Filter::named(tr!("twitter.composer.media").to_string()),
                    |filter, mime| filter.mime_type(*mime),
                );
                Chooser::open(tr!("twitter.composer.choose-media").to_string())
                    .parent(parent)
                    .accept_label(tr!("twitter.composer.attach").to_string())
                    .multiple(true)
                    .filter(filter)
                    .run()
            },
            move |twitter: &mut Twitter, chosen: rikka_dialog::Result<ChooserResponse>| match chosen
            {
                Ok(ChooserResponse::Files(paths)) => twitter.composer_mut(spot).attach(paths),
                Ok(ChooserResponse::Cancelled) => {}
                Err(error) => twitter.show_toast(error.to_string()),
            },
        );
    }

    fn send(&mut self, spot: Spot) {
        let Some(client) = self.client() else {
            return;
        };
        let limit = self.post_limit();
        let composer = self.composer_mut(spot);
        let draft = composer.draft_value();
        if composer.is_sending() || !draft.is_sendable(limit) {
            return;
        }
        let reply_to = composer.reply_to.as_ref().map(|tweet| tweet.id);
        composer.sending.set(true);
        composer.error_message.set(None);
        let (progress, uploads) = futures_channel::mpsc::unbounded::<Upload>();
        stream_keyed(
            (PROGRESS, spot),
            uploads,
            move |twitter: &mut Twitter, upload: Upload| {
                twitter.composer_mut(spot).progress.set(Some(upload));
            },
        );
        spawn_keyed(
            (SEND, spot),
            async move {
                client
                    .post(draft, move |upload: Upload| {
                        if progress.unbounded_send(upload).is_err() {
                            tracing::debug!("the view closed during an upload");
                        }
                    })
                    .await
            },
            move |twitter: &mut Twitter, sent: twitter_core::Result<Post>| {
                twitter.sent(spot, reply_to, sent)
            },
        );
    }

    fn sent(
        &mut self,
        spot: Spot,
        reply_to: Option<twitter_core::TweetId>,
        sent: twitter_core::Result<Post>,
    ) {
        let composer = self.composer_mut(spot);
        composer.sending.set(false);
        composer.progress.set(None);
        match sent {
            Ok(post) => {
                composer.reset();
                if spot == Spot::Sheet {
                    self.here_mut().composers.sheet_open.set(false);
                }
                self.show_toast(tr!("twitter.toast.sent").to_string());
                match reply_to {
                    Some(focal) => {
                        self.here_mut().feeds.add_reply(focal, post);
                    }
                    None => {
                        for feed in [Feed::ForYou, Feed::Following] {
                            self.here_mut()
                                .feeds
                                .prepend_post(&FeedKey::Home(feed), post.clone());
                        }
                        if let Some(me) = self.me().cloned() {
                            self.here_mut().feeds.invalidate(&FeedKey::Profile {
                                user: me.id,
                                handle: me.handle.to_lowercase(),
                                tab: twitter_client::ProfileTab::Posts,
                            });
                        }
                    }
                }
            }
            Err(error) => {
                if error.is_signed_out() {
                    self.signed_out_here();
                }
                self.composer_mut(spot)
                    .error_message
                    .set(Some(error.to_string()));
            }
        }
    }
}
