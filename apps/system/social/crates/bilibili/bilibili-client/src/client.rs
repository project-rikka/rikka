use std::sync::Arc;

use bilibili_api::{
    Address, Aid, Bvid, ChatPage, Cid, Comment, CommentPage, CommentSort, Conversation, Cursor,
    Danmaku, Dynamic, Error, Folder, FolderId, Listing, LivePlay, LiveRoom, Mid, Mode, Nav,
    NoticeKind, NoticePage, PLAY_REFERER, PlayInfo, PlayerInfo, Relation, ReplyPage, Request,
    Result, RoomId, Rpid, Source, Space, Subtitle, Thread, USER_AGENT, Unread, VideoDetail,
};
use rikka_types::{Locator, Remote};
use serde_json::Value;

use crate::runtime::run;
use crate::session::Session;

#[derive(Clone)]
pub struct Client {
    session: Arc<Session>,
    me: Option<Mid>,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Client")
            .field("me", &self.me)
            .finish_non_exhaustive()
    }
}

#[must_use]
pub fn stream_locator(url: &str, referer: &str) -> Locator {
    Locator::from(
        Remote::new(url)
            .with_header("Referer", referer)
            .with_header("User-Agent", USER_AGENT),
    )
}

#[must_use]
pub fn video_locator(url: &str) -> Locator {
    stream_locator(url, PLAY_REFERER)
}

impl Client {
    pub(crate) fn new(session: Session, me: Option<Mid>) -> Client {
        Client {
            session: Arc::new(session),
            me,
        }
    }

    pub(crate) fn session(&self) -> &Arc<Session> {
        &self.session
    }

    #[must_use]
    pub fn me(&self) -> Option<Mid> {
        self.me
    }

    #[must_use]
    pub fn is_signed_in(&self) -> bool {
        self.me.is_some()
    }

    fn mine(&self) -> Result<Mid> {
        self.me.ok_or(Error::SignedOut)
    }

    async fn data(&self, request: Request) -> Result<Value> {
        let session = Arc::clone(&self.session);
        run(async move { session.data(&request).await }).await
    }

    async fn action(&self, request: Request) -> Result<()> {
        self.data(request).await.map(drop)
    }

    pub async fn nav(&self) -> Result<Nav> {
        let session = Arc::clone(&self.session);
        let body = run(async move { session.body(&Request::nav()).await }).await?;
        Ok(Nav::from_json(body.get("data").unwrap_or(&Value::Null)))
    }

    pub async fn feed(&self, source: Source, cursor: Option<Cursor>) -> Result<Listing> {
        if source.needs_account() {
            self.mine()?;
        }
        let value = self.data(source.request(cursor.as_ref())).await?;
        source.parse(&value, cursor.as_ref())
    }

    pub async fn video(&self, bvid: &Bvid) -> Result<VideoDetail> {
        VideoDetail::from_json(&self.data(Request::video_detail(bvid)).await?)
    }

    pub async fn relation(&self, bvid: &Bvid) -> Result<Relation> {
        self.mine()?;
        Ok(Relation::from_json(
            &self.data(Request::relation(bvid)).await?,
        ))
    }

    pub async fn player_info(&self, bvid: &Bvid, cid: Cid) -> Result<PlayerInfo> {
        Ok(PlayerInfo::from_json(
            &self.data(Request::player_info(bvid, cid)).await?,
        ))
    }

    pub async fn play(&self, bvid: &Bvid, cid: Cid) -> Result<PlayInfo> {
        let value = self
            .data(Request::play_url(bvid, cid, self.is_signed_in()))
            .await?;
        PlayInfo::from_json(cid, &value)
    }

    pub async fn danmaku(&self, cid: Cid, aid: Aid, segment: u32) -> Result<Vec<Danmaku>> {
        let session = Arc::clone(&self.session);
        let request = Request::danmaku(cid, aid, segment);
        let bytes = run(async move { session.bytes(&request).await }).await?;
        bilibili_api::danmaku::segment(&bytes)
    }

    pub async fn subtitle(&self, url: &str) -> Result<Subtitle> {
        let session = Arc::clone(&self.session);
        let request = Request::subtitle(url);
        let text = run(async move { session.text(&request).await }).await?;
        Ok(Subtitle::from_json(&bilibili_api::parse_body(&text)?))
    }

    pub async fn send_danmaku(
        &self,
        bvid: &Bvid,
        cid: Cid,
        text: &str,
        at_ms: u64,
        color: u32,
        mode: Mode,
    ) -> Result<()> {
        self.mine()?;
        self.action(Request::send_danmaku(
            bvid,
            cid,
            text,
            at_ms,
            color,
            mode.code(),
            rikka_types::unix_millis() * 1000,
        ))
        .await
    }

    pub async fn heartbeat(&self, bvid: &Bvid, aid: Aid, cid: Cid, seconds: u64) -> Result<()> {
        self.mine()?;
        self.action(Request::heartbeat(bvid, cid, seconds)).await?;
        self.action(Request::report_progress(aid, cid, seconds))
            .await
    }

    pub async fn like(&self, bvid: &Bvid, liked: bool) -> Result<()> {
        self.mine()?;
        self.action(Request::like(bvid, liked)).await
    }

    pub async fn coin(&self, bvid: &Bvid, count: u32, like: bool) -> Result<()> {
        self.mine()?;
        self.action(Request::coin(bvid, count, like)).await
    }

    pub async fn triple(&self, bvid: &Bvid) -> Result<()> {
        self.mine()?;
        self.action(Request::triple(bvid)).await
    }

    pub async fn folders(&self, aid: Option<Aid>) -> Result<Vec<Folder>> {
        let me = self.mine()?;
        Ok(Folder::list(&self.data(Request::folders(me, aid)).await?))
    }

    pub async fn favorite(
        &self,
        aid: Aid,
        add: Vec<FolderId>,
        remove: Vec<FolderId>,
    ) -> Result<()> {
        self.mine()?;
        self.action(Request::favorite(aid, &add, &remove)).await
    }

    pub async fn watch_later(&self, aid: Aid, add: bool) -> Result<()> {
        self.mine()?;
        self.action(Request::watch_later(aid, add)).await
    }

    pub async fn follow(&self, mid: Mid, follow: bool) -> Result<()> {
        self.mine()?;
        self.action(Request::follow(mid, follow)).await
    }

    pub async fn space(&self, mid: Mid) -> Result<Space> {
        Space::from_json(&self.data(Request::space(mid)).await?)
    }

    pub async fn comments(
        &self,
        thread: Thread,
        sort: CommentSort,
        offset: Option<String>,
    ) -> Result<CommentPage> {
        let first = offset.is_none();
        let value = self
            .data(Request::comments(thread, sort, offset.as_deref()))
            .await;
        match value {
            Ok(value) => Ok(CommentPage::from_json(&value, first)),
            Err(Error::Refused { code: 12002, .. }) => Ok(CommentPage {
                closed: true,
                ..CommentPage::default()
            }),
            Err(error) => Err(error),
        }
    }

    pub async fn replies(&self, thread: Thread, root: Rpid, page: u32) -> Result<ReplyPage> {
        Ok(ReplyPage::from_json(
            &self.data(Request::replies(thread, root, page)).await?,
            page,
        ))
    }

    pub async fn comment(
        &self,
        thread: Thread,
        text: &str,
        root: Option<Rpid>,
        parent: Option<Rpid>,
    ) -> Result<Option<Comment>> {
        self.mine()?;
        let value = self
            .data(Request::comment(thread, text, root, parent))
            .await?;
        Ok(value.get("reply").and_then(Comment::from_json))
    }

    pub async fn like_comment(&self, thread: Thread, rpid: Rpid, liked: bool) -> Result<()> {
        self.mine()?;
        self.action(Request::like_comment(thread, rpid, liked))
            .await
    }

    pub async fn delete_comment(&self, thread: Thread, rpid: Rpid) -> Result<()> {
        self.mine()?;
        self.action(Request::delete_comment(thread, rpid)).await
    }

    pub async fn suggestions(&self, term: &str) -> Result<Vec<String>> {
        let session = Arc::clone(&self.session);
        let request = Request::suggestions(term);
        let text = run(async move { session.text(&request).await }).await?;
        Ok(bilibili_api::suggestions(&bilibili_api::parse_body(&text)?))
    }

    pub async fn dynamic(&self, id: &str) -> Result<Dynamic> {
        Dynamic::detail(&self.data(Request::dynamic(id)).await?)
    }

    pub async fn like_dynamic(&self, id: &str, liked: bool) -> Result<()> {
        self.mine()?;
        self.action(Request::like_dynamic(id, liked)).await
    }

    pub async fn post_dynamic(&self, text: &str, forwarding: Option<&str>) -> Result<()> {
        let me = self.mine()?;
        let salt = 1000 + (rikka_types::unix_millis() % 9000) as u32;
        self.action(Request::post_dynamic(
            me,
            text,
            forwarding,
            rikka_types::unix_seconds(),
            salt,
        ))
        .await
    }

    pub async fn conversations(&self) -> Result<Vec<Conversation>> {
        self.mine()?;
        let (mut conversations, _) =
            Conversation::list(&self.data(Request::conversations(None)).await?);
        let unnamed: Vec<Mid> = conversations
            .iter()
            .filter(|conversation| conversation.is_user() && conversation.name.is_none())
            .map(|conversation| conversation.talker)
            .collect();
        if !unnamed.is_empty() {
            match self.data(Request::user_cards(&unnamed)).await {
                Ok(cards) => {
                    for owner in bilibili_api::user_cards(&cards) {
                        for conversation in conversations
                            .iter_mut()
                            .filter(|conversation| conversation.talker == owner.mid)
                        {
                            conversation.name = Some(owner.name.clone());
                            conversation.face =
                                Some(owner.face.clone()).filter(|face| !face.is_empty());
                        }
                    }
                }
                Err(error) => tracing::debug!("failed to name bilibili conversations: {error}"),
            }
        }
        Ok(conversations)
    }

    pub async fn chat(&self, talker: Mid, kind: u32, older_than: Option<u64>) -> Result<ChatPage> {
        self.mine()?;
        Ok(ChatPage::from_json(
            &self.data(Request::chat(talker, kind, older_than)).await?,
        ))
    }

    pub async fn read_chat(&self, talker: Mid, kind: u32, seqno: u64) -> Result<()> {
        self.mine()?;
        self.action(Request::read_chat(talker, kind, seqno)).await
    }

    pub async fn send_message(&self, talker: Mid, text: &str) -> Result<()> {
        let me = self.mine()?;
        let device = self.session.device_id();
        self.action(Request::send_message(
            me,
            talker,
            text,
            &device,
            rikka_types::unix_seconds(),
        ))
        .await
    }

    pub async fn unread(&self) -> Result<Unread> {
        self.mine()?;
        Ok(Unread::from_json(&self.data(Request::unread()).await?))
    }

    pub async fn notices(
        &self,
        kind: NoticeKind,
        cursor: Option<(u64, i64)>,
    ) -> Result<NoticePage> {
        self.mine()?;
        Ok(NoticePage::from_json(
            kind,
            &self.data(Request::notices(kind, cursor)).await?,
        ))
    }

    pub async fn room(&self, room: RoomId) -> Result<LiveRoom> {
        LiveRoom::from_info(&self.data(Request::room_info(room)).await?)
    }

    pub async fn room_play(&self, room: RoomId, qn: Option<u32>) -> Result<LivePlay> {
        Ok(LivePlay::from_json(
            &self.data(Request::room_play(room, qn)).await?,
        ))
    }

    pub async fn enter_room(&self, room: RoomId) -> Result<()> {
        self.mine()?;
        self.action(Request::enter_room(room)).await
    }

    pub async fn send_live(&self, room: RoomId, text: &str) -> Result<()> {
        self.mine()?;
        self.action(Request::send_live(room, text, rikka_types::unix_seconds()))
            .await
    }

    pub async fn resolve_short(&self, code: &str) -> Result<Address> {
        let session = Arc::clone(&self.session);
        let request = Request::resolve_short(code);
        let landed = run(async move { session.landing(&request).await }).await?;
        match Address::parse(&landed) {
            Some(Address::Short(_)) | None => Err(Error::Missing(landed)),
            Some(address) => Ok(address),
        }
    }

    pub async fn sign_out(&self) -> Result<()> {
        self.mine()?;
        self.action(Request::sign_out()).await
    }
}
