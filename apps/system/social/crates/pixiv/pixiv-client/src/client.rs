use std::sync::Arc;

use pixiv_api::{
    BookmarkDetail, BookmarkTag, Comment, CommentId, Cursor, Illust, IllustId, Listing,
    Notification, NotificationId, Novel, NovelId, NovelText, Page, Profile, Request, Result,
    Source, Speech, Stamp, Subject, Tag, TrendTag, Ugoira, UgoiraQuality, UserId, Visibility, Work,
    parse,
};
use rikka_net::Bytes;

use crate::runtime::run;
use crate::session::Session;
use crate::ugoira::{Animation, unpack};

#[derive(Clone)]
pub struct Client {
    session: Arc<Session>,
    me: UserId,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Client")
            .field("me", &self.me)
            .finish_non_exhaustive()
    }
}

impl Client {
    pub(crate) fn new(session: Session, me: UserId) -> Client {
        Client {
            session: Arc::new(session),
            me,
        }
    }

    #[must_use]
    pub fn me(&self) -> UserId {
        self.me
    }

    async fn json(&self, request: Request) -> Result<serde_json::Value> {
        let session = Arc::clone(&self.session);
        run(async move { session.json(&request).await }).await
    }

    async fn action(&self, request: Request) -> Result<()> {
        self.json(request).await.map(drop)
    }

    pub async fn feed(&self, source: Source, cursor: Option<Cursor>) -> Result<Listing> {
        let value = self.json(source.request(cursor.as_ref())).await?;
        source.parse(&value, cursor.is_none())
    }

    pub async fn illust(&self, id: IllustId) -> Result<Illust> {
        parse::illust(&self.json(Request::illust(id)).await?)
    }

    pub async fn novel(&self, id: NovelId) -> Result<Novel> {
        parse::novel(&self.json(Request::novel(id)).await?)
    }

    pub async fn novel_text(&self, id: NovelId) -> Result<NovelText> {
        let session = Arc::clone(&self.session);
        let html = run(async move { session.text(&Request::novel_text(id)).await }).await?;
        NovelText::from_html(&html)
    }

    pub async fn ugoira(&self, id: IllustId) -> Result<Ugoira> {
        parse::ugoira(&self.json(Request::ugoira(id)).await?)
    }

    pub async fn animation(&self, ugoira: Ugoira, quality: UgoiraQuality) -> Result<Animation> {
        let zip = self.picture(ugoira.zip_url(quality)).await?;
        run(async move {
            tokio::task::spawn_blocking(move || unpack(zip, &ugoira))
                .await
                .map_err(|_| pixiv_api::Error::Cancelled)?
        })
        .await
    }

    pub async fn profile(&self, user: UserId) -> Result<Profile> {
        parse::profile(&self.json(Request::user(user)).await?)
    }

    pub async fn comments(
        &self,
        subject: Subject,
        cursor: Option<Cursor>,
    ) -> Result<Page<Comment>> {
        let request = match &cursor {
            Some(cursor) => Request::next(cursor),
            None => Request::comments(subject),
        };
        Ok(parse::comments(&self.json(request).await?))
    }

    pub async fn replies(
        &self,
        subject: Subject,
        comment: CommentId,
        cursor: Option<Cursor>,
    ) -> Result<Page<Comment>> {
        let request = match &cursor {
            Some(cursor) => Request::next(cursor),
            None => Request::replies(subject, comment),
        };
        Ok(parse::comments(&self.json(request).await?))
    }

    pub async fn comment(
        &self,
        subject: Subject,
        speech: Speech,
        parent: Option<CommentId>,
    ) -> Result<Comment> {
        parse::comment(
            &self
                .json(Request::comment(subject, &speech, parent))
                .await?,
        )
    }

    pub async fn delete_comment(&self, subject: Subject, comment: CommentId) -> Result<()> {
        self.action(Request::delete_comment(subject, comment)).await
    }

    pub async fn stamps(&self) -> Result<Vec<Stamp>> {
        Ok(parse::stamps(&self.json(Request::stamps()).await?))
    }

    pub async fn bookmark(
        &self,
        subject: Subject,
        visibility: Visibility,
        tags: Vec<String>,
    ) -> Result<()> {
        self.action(Request::bookmark(subject, visibility, &tags))
            .await
    }

    pub async fn unbookmark(&self, subject: Subject) -> Result<()> {
        self.action(Request::unbookmark(subject)).await
    }

    pub async fn bookmark_detail(&self, subject: Subject) -> Result<BookmarkDetail> {
        parse::bookmark_detail(&self.json(Request::bookmark_detail(subject)).await?)
    }

    pub async fn bookmark_tags(
        &self,
        work: Work,
        visibility: Visibility,
    ) -> Result<Vec<BookmarkTag>> {
        let mut page = parse::bookmark_tags(
            &self
                .json(Request::bookmark_tags(self.me, work, visibility))
                .await?,
        );
        while let Some(cursor) = page.next.take() {
            page.append(parse::bookmark_tags(
                &self.json(Request::next(&cursor)).await?,
            ));
        }
        Ok(page.items)
    }

    pub async fn follow(&self, user: UserId, visibility: Visibility) -> Result<()> {
        self.action(Request::follow(user, visibility)).await
    }

    pub async fn unfollow(&self, user: UserId) -> Result<()> {
        self.action(Request::unfollow(user)).await
    }

    pub async fn notifications(&self, cursor: Option<Cursor>) -> Result<Page<Notification>> {
        let request = match &cursor {
            Some(cursor) => Request::next(cursor),
            None => Request::notifications(),
        };
        Ok(parse::notifications(&self.json(request).await?))
    }

    pub async fn notification_group(&self, id: NotificationId) -> Result<Page<Notification>> {
        Ok(parse::notifications(
            &self.json(Request::notification_group(id)).await?,
        ))
    }

    pub async fn autocomplete(&self, word: String) -> Result<Vec<Tag>> {
        Ok(parse::autocomplete(
            &self.json(Request::autocomplete(&word)).await?,
        ))
    }

    pub async fn trending(&self, work: Work) -> Result<Vec<TrendTag>> {
        Ok(parse::trend_tags(
            &self.json(Request::trending(work)).await?,
        ))
    }

    pub async fn set_marker(&self, novel: NovelId, page: u32) -> Result<()> {
        self.action(Request::set_marker(novel, page)).await
    }

    pub async fn picture(&self, url: String) -> Result<Bytes> {
        let session = Arc::clone(&self.session);
        run(async move { session.picture(&url).await }).await
    }
}
