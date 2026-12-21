use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tokio::io::AsyncReadExt;
use twitter_core::{
    Cookies, Cursor, Draft, Error, List, ListId, MediaId, NotificationTab, Page, Poll, Post,
    Result, TweetId, User, UserId,
};
use twitter_web::responses::{self, BadgeCounts, Conversation, Typeahead};
use twitter_web::{
    ALREADY_RETWEETED, Composition, DUPLICATE_BOOKMARK, DUPLICATE_FAVORITE, Engagers, Feed,
    MediaCategory, People, Processing, ProfileTab, Ranking, Relation, SearchTab, UPLOAD_CHUNK,
};

use crate::chat::Chats;
use crate::runtime::run;
use crate::session::Session;

const PROCESSING_LIMIT: Duration = Duration::from_secs(600);

#[derive(Clone)]
pub struct Client {
    session: Arc<Session>,
    me: UserId,
    chats: Chats,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Upload {
    pub index: usize,
    pub sent: u64,
    pub total: u64,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Client")
            .field("me", &self.me)
            .finish_non_exhaustive()
    }
}

fn accepted(result: Result<Value>, duplicate: u32) -> Result<()> {
    match result {
        Ok(_) => Ok(()),
        Err(Error::Refused { code, .. }) if code == duplicate => Ok(()),
        Err(error) => Err(error),
    }
}

impl Client {
    pub(crate) fn new(
        session: Session,
        me: UserId,
        chat_secret: Option<rikka_account_book::FolderSecret>,
    ) -> Client {
        let session = Arc::new(session);
        Client {
            chats: Chats::new(session.clone(), me, chat_secret),
            session,
            me,
        }
    }

    #[must_use]
    pub fn chats(&self) -> &Chats {
        &self.chats
    }

    #[must_use]
    pub fn me(&self) -> UserId {
        self.me
    }

    #[must_use]
    pub fn cookies(&self) -> Cookies {
        self.session.cookies()
    }

    async fn timeline(&self, request: twitter_web::GraphqlRequest) -> Result<Page> {
        let session = self.session.clone();
        run(async move {
            let response = session.graphql(&request).await?;
            Ok(responses::timeline(&response))
        })
        .await
    }

    async fn call(&self, request: twitter_web::GraphqlRequest) -> Result<Value> {
        let session = self.session.clone();
        run(async move { session.graphql(&request).await }).await
    }

    pub async fn home(
        &self,
        feed: Feed,
        cursor: Option<Cursor>,
        seen: Vec<TweetId>,
    ) -> Result<Page> {
        self.timeline(twitter_web::home(feed, cursor.as_ref(), &seen))
            .await
    }

    pub async fn conversation(
        &self,
        focal: TweetId,
        cursor: Option<Cursor>,
        ranking: Ranking,
    ) -> Result<Conversation> {
        let response = self
            .call(twitter_web::conversation(focal, cursor.as_ref(), ranking))
            .await?;
        Ok(responses::conversation(&response, focal))
    }

    pub async fn tweet(&self, id: TweetId) -> Result<Post> {
        let response = self.call(twitter_web::tweet(id)).await?;
        responses::single_tweet(&response)
    }

    pub async fn profile(&self, handle: String) -> Result<Arc<User>> {
        let response = self.call(twitter_web::profile(&handle)).await?;
        responses::profile(&response, &handle)
    }

    pub async fn users(&self, ids: Vec<UserId>) -> Result<Vec<Arc<User>>> {
        let response = self.call(twitter_web::users(&ids)).await?;
        Ok(responses::users(&response))
    }

    pub async fn myself(&self) -> Result<Arc<User>> {
        let me = self.me;
        let user = self
            .users(vec![me])
            .await?
            .into_iter()
            .find(|user| user.id == me)
            .ok_or_else(|| Error::SignedOut("the signed-in account is unavailable".to_owned()))?;
        self.profile(user.handle.clone()).await.or(Ok(user))
    }

    pub async fn profile_timeline(
        &self,
        tab: ProfileTab,
        user: Arc<User>,
        cursor: Option<Cursor>,
    ) -> Result<Page> {
        self.timeline(twitter_web::profile_timeline(
            tab,
            &user.handle,
            user.id,
            cursor.as_ref(),
        ))
        .await
    }

    pub async fn people(
        &self,
        kind: People,
        handle: String,
        cursor: Option<Cursor>,
    ) -> Result<Page> {
        self.timeline(twitter_web::people(kind, &handle, cursor.as_ref()))
            .await
    }

    pub async fn engagers(
        &self,
        kind: Engagers,
        tweet: TweetId,
        cursor: Option<Cursor>,
    ) -> Result<Page> {
        self.timeline(twitter_web::engagers(kind, tweet, cursor.as_ref()))
            .await
    }

    pub async fn search(
        &self,
        query: String,
        tab: SearchTab,
        cursor: Option<Cursor>,
    ) -> Result<Page> {
        self.timeline(twitter_web::search(&query, tab, cursor.as_ref()))
            .await
    }

    pub async fn typeahead(&self, query: String) -> Result<Typeahead> {
        let response = self.call(twitter_web::typeahead(&query)).await?;
        Ok(responses::typeahead(&response))
    }

    pub async fn trends(&self, cursor: Option<Cursor>) -> Result<Page> {
        self.timeline(twitter_web::trends(cursor.as_ref())).await
    }

    pub async fn explore(&self, cursor: Option<Cursor>) -> Result<Page> {
        self.timeline(twitter_web::explore(cursor.as_ref())).await
    }

    pub async fn notifications(
        &self,
        tab: NotificationTab,
        cursor: Option<Cursor>,
    ) -> Result<Page> {
        self.timeline(twitter_web::notifications(tab, cursor.as_ref()))
            .await
    }

    pub async fn mark_notifications_seen(
        &self,
        tab: NotificationTab,
        cursor: Cursor,
    ) -> Result<()> {
        self.call(twitter_web::notifications_seen(tab, &cursor))
            .await
            .map(drop)
    }

    pub async fn badge_counts(&self) -> Result<BadgeCounts> {
        let response = self.call(twitter_web::badge_counts()).await?;
        Ok(responses::badge_counts(&response))
    }

    pub async fn bookmarks(&self, cursor: Option<Cursor>) -> Result<Page> {
        self.timeline(twitter_web::bookmarks(cursor.as_ref())).await
    }

    pub async fn own_lists(&self, cursor: Option<Cursor>) -> Result<Page> {
        self.timeline(twitter_web::own_lists(cursor.as_ref())).await
    }

    pub async fn user_lists(&self, handle: String, cursor: Option<Cursor>) -> Result<Page> {
        self.timeline(twitter_web::user_lists(&handle, cursor.as_ref()))
            .await
    }

    pub async fn list(&self, id: ListId) -> Result<List> {
        let response = self.call(twitter_web::list(id)).await?;
        responses::list_info(&response)
    }

    pub async fn list_timeline(&self, id: ListId, cursor: Option<Cursor>) -> Result<Page> {
        self.timeline(twitter_web::list_timeline(id, cursor.as_ref()))
            .await
    }

    pub async fn list_members(&self, id: ListId, cursor: Option<Cursor>) -> Result<Page> {
        self.timeline(twitter_web::list_members(id, cursor.as_ref()))
            .await
    }

    pub async fn create_list(
        &self,
        name: String,
        description: String,
        private: bool,
    ) -> Result<List> {
        let response = self
            .call(twitter_web::create_list(&name, &description, private))
            .await?;
        responses::list_info(&response)
    }

    pub async fn set_list_member(&self, list: ListId, user: UserId, member: bool) -> Result<()> {
        self.call(twitter_web::list_membership(list, user, member))
            .await
            .map(drop)
    }

    pub async fn subscribe_list(&self, list: ListId, subscribed: bool) -> Result<()> {
        self.call(twitter_web::list_subscription(list, subscribed))
            .await
            .map(drop)
    }

    pub async fn like(&self, tweet: TweetId, liked: bool) -> Result<()> {
        accepted(
            self.call(twitter_web::like(tweet, liked)).await,
            DUPLICATE_FAVORITE,
        )
    }

    pub async fn repost(&self, tweet: TweetId, reposted: bool) -> Result<()> {
        accepted(
            self.call(twitter_web::repost(tweet, reposted)).await,
            ALREADY_RETWEETED,
        )
    }

    pub async fn bookmark(&self, tweet: TweetId, bookmarked: bool) -> Result<()> {
        accepted(
            self.call(twitter_web::bookmark(tweet, bookmarked)).await,
            DUPLICATE_BOOKMARK,
        )
    }

    pub async fn delete(&self, tweet: TweetId) -> Result<()> {
        self.call(twitter_web::delete(tweet)).await.map(drop)
    }

    pub async fn pin(&self, tweet: TweetId, pinned: bool) -> Result<()> {
        let session = self.session.clone();
        let request = twitter_web::pin(tweet, pinned);
        run(async move { session.form(&request).await.map(drop) }).await
    }

    pub async fn relate(&self, user: UserId, relation: Relation) -> Result<()> {
        let session = self.session.clone();
        let request = twitter_web::relation(relation, user);
        run(async move { session.form(&request).await.map(drop) }).await
    }

    pub async fn vote(&self, poll: Poll, tweet: TweetId, choice: usize) -> Result<()> {
        let session = self.session.clone();
        let request = twitter_web::poll_vote(&poll, tweet, choice);
        run(async move { session.form(&request).await.map(drop) }).await
    }

    pub async fn post(
        &self,
        draft: Draft,
        progress: impl Fn(Upload) + Send + Sync + 'static,
    ) -> Result<Post> {
        let session = self.session.clone();
        run(async move {
            let progress = Arc::new(progress);
            let mut media = Vec::new();
            for (index, attachment) in draft.media.iter().enumerate() {
                let id = match attachment.uploaded {
                    Some(id) => id,
                    None => {
                        let progress = progress.clone();
                        upload(
                            &session,
                            &attachment.path,
                            &attachment.alt,
                            move |sent, total| {
                                progress(Upload { index, sent, total });
                            },
                        )
                        .await?
                    }
                };
                media.push(id);
            }
            let card_uri = match &draft.poll {
                Some(poll) => {
                    let response = session
                        .form(&twitter_web::poll_card(&poll.choices, poll.minutes))
                        .await?;
                    Some(
                        twitter_web::created_card(&response)
                            .ok_or_else(|| Error::unreadable("poll card"))?,
                    )
                }
                None => None,
            };
            let composition = Composition {
                long: draft.length() > twitter_core::POST_LIMIT,
                text: draft.text.clone(),
                reply_to: draft.reply_to,
                attachment_url: draft.quote.clone(),
                media,
                sensitive: false,
                card_uri,
                audience: draft.audience,
            };
            let response = session.graphql(&twitter_web::compose(&composition)).await?;
            responses::created_tweet(&response)
        })
        .await
    }
}

async fn upload(
    session: &Session,
    path: &Path,
    alt: &str,
    progress: impl Fn(u64, u64),
) -> Result<MediaId> {
    let unreadable = |error: std::io::Error| {
        Error::Unreachable(format!("cannot read {}: {error}", path.display()))
    };
    let mut file = tokio::fs::File::open(path).await.map_err(unreadable)?;
    let total = file.metadata().await.map_err(unreadable)?.len();
    let mime = mime_guess::from_path(path)
        .first_raw()
        .unwrap_or("application/octet-stream")
        .to_owned();
    let category = MediaCategory::from_mime(&mime);
    let init = session
        .post_empty(&twitter_web::upload_init(total, &mime, category))
        .await?;
    let media =
        twitter_web::uploaded_media(&init).ok_or_else(|| Error::unreadable("media upload"))?;
    let mut sent = 0;
    let mut segment = 0;
    while sent < total {
        let size = (total - sent).min(UPLOAD_CHUNK as u64) as usize;
        let mut chunk = vec![0; size];
        file.read_exact(&mut chunk).await.map_err(unreadable)?;
        let form = rikka_net::Form::new().part(
            "media",
            rikka_net::Part::bytes(chunk)
                .file_name(file_name(path))
                .content_type("application/octet-stream"),
        );
        session
            .upload(&twitter_web::upload_append(&media, segment), form)
            .await?;
        sent += size as u64;
        segment += 1;
        progress(sent, total);
    }
    let mut status = session
        .post_empty(&twitter_web::upload_finalize(&media))
        .await?;
    let started = std::time::Instant::now();
    loop {
        match twitter_web::processing(&status) {
            Processing::Done => break,
            Processing::Failed(reason) => {
                return Err(Error::Refused {
                    code: 0,
                    message: reason,
                });
            }
            Processing::Waiting { seconds, .. } => {
                if started.elapsed() > PROCESSING_LIMIT {
                    return Err(Error::Unreachable("media processing timed out".to_owned()));
                }
                tokio::time::sleep(Duration::from_secs(seconds)).await;
                status = session.get(&twitter_web::upload_status(&media)).await?;
            }
        }
    }
    if !alt.trim().is_empty() {
        let (url, body) = twitter_web::media_metadata(&media, alt.trim());
        session.post_json(&url, body).await?;
    }
    media
        .parse()
        .map(MediaId::new)
        .map_err(|_| Error::unreadable("media id"))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| PathBuf::from("media"), PathBuf::from)
        .to_string_lossy()
        .into_owned()
}
