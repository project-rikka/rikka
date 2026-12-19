use serde_json::{Value, json};

use crate::comment::CommentSort;
use crate::ids::{Aid, Bvid, Cid, FolderId, Mid, RoomId, Rpid, Thread};

pub(crate) const API: &str = "https://api.bilibili.com";
pub(crate) const APP: &str = "https://app.bilibili.com";
pub(crate) const LIVE: &str = "https://api.live.bilibili.com";
pub(crate) const VC: &str = "https://api.vc.bilibili.com";
pub(crate) const PASSPORT: &str = "https://passport.bilibili.com";
pub(crate) const WWW: &str = "https://www.bilibili.com/";
pub(crate) const SPACE: &str = "https://space.bilibili.com/";
pub(crate) const LIVE_SITE: &str = "https://live.bilibili.com/";
pub(crate) const MESSAGE_SITE: &str = "https://message.bilibili.com/";
pub(crate) const DYNAMIC_SITE: &str = "https://t.bilibili.com/";
pub(crate) const DYNAMIC_FEATURES: &str = "itemOpusStyle,listOnlyfans,opusBigCover,onlyfansVote,decorationCard,onlyfansAssetsV2,forwardListHidden,ugcDelete,onlyfansQaCard,commentsNewVersion";
const APP_BUILD: &str = "8430300";
const APP_VERSION: &str = "8.43.0";
const APP_STATISTICS: &str = r#"{"appId":1,"platform":3,"version":"8.43.0","abtest":""}"#;
const WEB_STATISTICS: &str = r#"{"appId":100,"platform":5}"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Method {
    Get,
    Post,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Signing {
    Plain,
    Wbi,
    App,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Csrf {
    None,
    Form,
    FormAndToken,
    Query,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    None,
    Form(Vec<(String, String)>),
    Json(Value),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub query: Vec<(String, String)>,
    pub body: Body,
    pub signing: Signing,
    pub csrf: Csrf,
    pub referer: String,
    pub origin: Option<String>,
    pub risk: bool,
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

impl Request {
    fn new(method: Method, host: &str, path: &str) -> Request {
        Request {
            method,
            url: format!("{host}{path}"),
            query: Vec::new(),
            body: Body::None,
            signing: Signing::Plain,
            csrf: Csrf::None,
            referer: WWW.to_owned(),
            origin: None,
            risk: false,
        }
    }

    pub(crate) fn get(host: &str, path: &str) -> Request {
        Request::new(Method::Get, host, path)
    }

    fn post(host: &str, path: &str) -> Request {
        let mut request = Request::new(Method::Post, host, path);
        request.body = Body::Form(Vec::new());
        request.csrf = Csrf::Form;
        request.origin = Some(WWW.trim_end_matches('/').to_owned());
        request
    }

    pub(crate) fn query(mut self, list: &[(&str, &str)]) -> Request {
        self.query.extend(pairs(list));
        self
    }

    pub(crate) fn param(mut self, name: &str, value: impl ToString) -> Request {
        self.query.push((name.to_owned(), value.to_string()));
        self
    }

    fn form(mut self, list: &[(&str, &str)]) -> Request {
        if let Body::Form(form) = &mut self.body {
            form.extend(pairs(list));
        }
        self
    }

    fn field(mut self, name: &str, value: impl ToString) -> Request {
        if let Body::Form(form) = &mut self.body {
            form.push((name.to_owned(), value.to_string()));
        }
        self
    }

    fn json(mut self, value: Value) -> Request {
        self.body = Body::Json(value);
        self.csrf = Csrf::Query;
        self
    }

    pub(crate) fn wbi(mut self) -> Request {
        self.signing = Signing::Wbi;
        self
    }

    pub(crate) fn risky(mut self) -> Request {
        self.signing = Signing::Wbi;
        self.risk = true;
        self
    }

    fn csrf(mut self, csrf: Csrf) -> Request {
        self.csrf = csrf;
        self
    }

    pub(crate) fn referer(mut self, referer: impl Into<String>) -> Request {
        self.referer = referer.into();
        self
    }

    fn origin(mut self, origin: &str) -> Request {
        self.origin = Some(origin.trim_end_matches('/').to_owned());
        self
    }

    fn app_signed(mut self) -> Request {
        self.signing = Signing::App;
        self
    }

    pub(crate) fn app(self) -> Request {
        self.app_signed().query(&[
            ("build", APP_BUILD),
            ("version", APP_VERSION),
            ("c_locale", "zh_CN"),
            ("s_locale", "zh_CN"),
            ("channel", "master"),
            ("mobi_app", "android"),
            ("platform", "android"),
            ("statistics", APP_STATISTICS),
        ])
    }

    #[must_use]
    pub fn nav() -> Request {
        Request::get(API, "/x/web-interface/nav")
    }

    #[must_use]
    pub fn finger() -> Request {
        Request::get(API, "/x/frontend/finger/spi")
    }

    #[must_use]
    pub fn home_page() -> Request {
        Request::get("https://www.bilibili.com", "/")
    }

    #[must_use]
    pub fn activate(payload: &str) -> Request {
        Request::post(API, "/x/internal/gaia-gateway/ExClimbWuzhi")
            .json(json!({ "payload": payload }))
            .csrf(Csrf::None)
    }

    #[must_use]
    pub fn ticket(now: u64) -> Request {
        Request::post(API, "/bapis/bilibili.api.ticket.v1.Ticket/GenWebTicket")
            .csrf(Csrf::None)
            .query(&[("key_id", "ec02")])
            .param("hexsign", crate::sign::ticket_sign(now))
            .param("context[ts]", now)
    }

    #[must_use]
    pub fn cookie_info() -> Request {
        Request::get(PASSPORT, "/x/passport-login/web/cookie/info").csrf(Csrf::Query)
    }

    #[must_use]
    pub fn correspond(path: &str) -> Request {
        Request::get("https://www.bilibili.com", &format!("/correspond/1/{path}"))
    }

    #[must_use]
    pub fn refresh_cookie(refresh_csrf: &str, refresh_token: &str) -> Request {
        Request::post(PASSPORT, "/x/passport-login/web/cookie/refresh").form(&[
            ("refresh_csrf", refresh_csrf),
            ("source", "main_web"),
            ("refresh_token", refresh_token),
        ])
    }

    #[must_use]
    pub fn confirm_refresh(previous_token: &str) -> Request {
        Request::post(PASSPORT, "/x/passport-login/web/confirm/refresh")
            .form(&[("refresh_token", previous_token)])
    }

    #[must_use]
    pub fn refresh_tokens(access_token: &str, refresh_token: &str) -> Request {
        Request::post(PASSPORT, "/x/passport-login/oauth2/refresh_token")
            .csrf(Csrf::None)
            .app_signed()
            .form(&[
                ("access_key", access_token),
                ("refresh_token", refresh_token),
                ("local_id", "0"),
            ])
    }

    #[must_use]
    pub fn qr_code() -> Request {
        Request::post(PASSPORT, "/x/passport-tv-login/qrcode/auth_code")
            .csrf(Csrf::None)
            .app_signed()
            .form(&[
                ("local_id", "0"),
                ("platform", "android"),
                ("mobi_app", "android_hd"),
            ])
    }

    #[must_use]
    pub fn qr_poll(code: &str) -> Request {
        Request::post(PASSPORT, "/x/passport-tv-login/qrcode/poll")
            .csrf(Csrf::None)
            .app_signed()
            .form(&[("auth_code", code), ("local_id", "0")])
    }

    #[must_use]
    pub fn sign_out() -> Request {
        Request::post(PASSPORT, "/login/exit/v2").csrf(Csrf::FormAndToken)
    }

    #[must_use]
    pub fn video_detail(bvid: &Bvid) -> Request {
        Request::get(API, "/x/web-interface/wbi/view/detail")
            .param("bvid", bvid)
            .query(&[("need_view", "1"), ("web_location", "1315873")])
            .wbi()
    }

    #[must_use]
    pub fn relation(bvid: &Bvid) -> Request {
        Request::get(API, "/x/web-interface/archive/relation")
            .param("aid", bvid.to_aid())
            .param("bvid", bvid)
    }

    #[must_use]
    pub fn player_info(bvid: &Bvid, cid: Cid) -> Request {
        Request::get(API, "/x/player/wbi/v2")
            .param("bvid", bvid)
            .param("cid", cid)
            .wbi()
    }

    #[must_use]
    pub fn play_url(bvid: &Bvid, cid: Cid, signed_in: bool) -> Request {
        let request = Request::get(API, "/x/player/wbi/playurl")
            .param("bvid", bvid)
            .param("cid", cid)
            .query(&[
                ("qn", "127"),
                ("fnval", "4048"),
                ("fnver", "0"),
                ("fourk", "1"),
                ("voice_balance", "1"),
                ("gaia_source", "pre-load"),
                ("isGaiaAvoided", "true"),
                ("web_location", "1315873"),
            ])
            .risky()
            .referer(crate::address::Address::video(bvid.clone()).url());
        match signed_in {
            true => request,
            false => request.query(&[("try_look", "1")]),
        }
    }

    #[must_use]
    pub fn online(bvid: &Bvid, cid: Cid) -> Request {
        Request::get(API, "/x/player/online/total")
            .param("bvid", bvid)
            .param("cid", cid)
    }

    #[must_use]
    pub fn danmaku(cid: Cid, aid: Aid, segment: u32) -> Request {
        Request::get(API, "/x/v2/dm/wbi/web/seg.so")
            .query(&[("type", "1")])
            .param("oid", cid)
            .param("pid", aid)
            .param("segment_index", segment)
            .query(&[("web_location", "1315873")])
            .wbi()
    }

    #[must_use]
    pub fn send_danmaku(
        bvid: &Bvid,
        cid: Cid,
        text: &str,
        at_ms: u64,
        color: u32,
        mode: u32,
        now_us: u64,
    ) -> Request {
        Request::post(API, "/x/v2/dm/post")
            .form(&[
                ("type", "1"),
                ("fontsize", "25"),
                ("pool", "0"),
                ("plat", "1"),
            ])
            .field("oid", cid)
            .field("bvid", bvid)
            .field("msg", text)
            .field("progress", at_ms)
            .field("color", color)
            .field("mode", mode)
            .field("rnd", now_us)
            .referer(crate::address::Address::video(bvid.clone()).url())
    }

    #[must_use]
    pub fn subtitle(url: &str) -> Request {
        Request::get(url, "")
    }

    #[must_use]
    pub fn heartbeat(bvid: &Bvid, cid: Cid, played: u64) -> Request {
        Request::post(API, "/x/click-interface/web/heartbeat")
            .field("bvid", bvid)
            .field("cid", cid)
            .field("played_time", played)
            .form(&[("type", "3"), ("dt", "2"), ("play_type", "0")])
    }

    #[must_use]
    pub fn report_progress(aid: Aid, cid: Cid, seconds: u64) -> Request {
        Request::post(API, "/x/v2/history/report")
            .field("aid", aid)
            .field("cid", cid)
            .field("progress", seconds)
            .form(&[("platform", "web")])
    }

    #[must_use]
    pub fn like(bvid: &Bvid, liked: bool) -> Request {
        Request::post(API, "/x/web-interface/archive/like")
            .field("aid", bvid.to_aid())
            .field("like", if liked { 1 } else { 2 })
            .referer(crate::address::Address::video(bvid.clone()).url())
    }

    #[must_use]
    pub fn coin(bvid: &Bvid, count: u32, like: bool) -> Request {
        Request::post(API, "/x/web-interface/coin/add")
            .field("aid", bvid.to_aid())
            .field("multiply", count)
            .field("select_like", u8::from(like))
            .form(&[
                ("cross_domain", "true"),
                ("eab_x", "1"),
                ("ramval", "0"),
                ("source", "web_normal"),
                ("ga", "1"),
            ])
            .referer(crate::address::Address::video(bvid.clone()).url())
    }

    #[must_use]
    pub fn triple(bvid: &Bvid) -> Request {
        Request::post(API, "/x/web-interface/archive/like/triple")
            .field("aid", bvid.to_aid())
            .form(&[
                ("eab_x", "2"),
                ("ramval", "0"),
                ("source", "web_normal"),
                ("ga", "1"),
                ("spmid", "333.788.0.0"),
                ("statistics", WEB_STATISTICS),
            ])
            .referer(crate::address::Address::video(bvid.clone()).url())
    }

    #[must_use]
    pub fn folders(me: Mid, aid: Option<Aid>) -> Request {
        let request = Request::get(API, "/x/v3/fav/folder/created/list-all")
            .param("up_mid", me)
            .query(&[("type", "2"), ("web_location", "333.1387")]);
        match aid {
            Some(aid) => request.param("rid", aid),
            None => request,
        }
    }

    #[must_use]
    pub fn favorite(aid: Aid, add: &[FolderId], remove: &[FolderId]) -> Request {
        let join = |ids: &[FolderId]| {
            ids.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",")
        };
        Request::post(API, "/x/v3/fav/resource/deal")
            .field("rid", aid)
            .form(&[
                ("type", "2"),
                ("platform", "web"),
                ("eab_x", "1"),
                ("ramval", "0"),
                ("ga", "1"),
                ("gaia_source", "web_normal"),
            ])
            .field("add_media_ids", join(add))
            .field("del_media_ids", join(remove))
    }

    #[must_use]
    pub fn watch_later(aid: Aid, add: bool) -> Request {
        match add {
            true => Request::post(API, "/x/v2/history/toview/add").field("aid", aid),
            false => Request::post(API, "/x/v2/history/toview/v2/dels")
                .field("resources", format!("{aid}:2")),
        }
    }

    #[must_use]
    pub fn follow(mid: Mid, follow: bool) -> Request {
        Request::post(API, "/x/relation/modify")
            .query(&[("statistics", WEB_STATISTICS)])
            .field("fid", mid)
            .field("act", if follow { 1 } else { 2 })
            .form(&[
                ("re_src", "11"),
                ("gaia_source", "web_main"),
                ("spmid", "333.1387"),
            ])
            .origin("https://space.bilibili.com")
            .referer(format!("{SPACE}{mid}"))
    }

    #[must_use]
    pub fn space(mid: Mid) -> Request {
        Request::get(APP, "/x/v2/space").param("vmid", mid).app()
    }

    #[must_use]
    pub fn comments(thread: Thread, sort: CommentSort, offset: Option<&str>) -> Request {
        let pagination = json!({ "offset": offset.unwrap_or_default() }).to_string();
        let request = Request::get(API, "/x/v2/reply/wbi/main")
            .param("oid", thread.oid)
            .param("type", thread.kind)
            .param("mode", sort.mode())
            .param("pagination_str", pagination)
            .query(&[("plat", "1"), ("web_location", "1315875")])
            .wbi();
        match offset {
            None => request.query(&[("seek_rpid", "")]),
            Some(_) => request,
        }
    }

    #[must_use]
    pub fn replies(thread: Thread, root: Rpid, page: u32) -> Request {
        Request::get(API, "/x/v2/reply/reply")
            .param("oid", thread.oid)
            .param("type", thread.kind)
            .param("root", root)
            .param("pn", page)
            .query(&[("ps", "20"), ("web_location", "333.788")])
    }

    #[must_use]
    pub fn comment(
        thread: Thread,
        text: &str,
        root: Option<Rpid>,
        parent: Option<Rpid>,
    ) -> Request {
        let mut request = Request::post(API, "/x/v2/reply/add")
            .field("oid", thread.oid)
            .field("type", thread.kind)
            .field("message", text)
            .form(&[("plat", "1")]);
        if let Some(root) = root {
            request = request.field("root", root);
        }
        if let Some(parent) = parent {
            request = request.field("parent", parent);
        }
        request
    }

    #[must_use]
    pub fn like_comment(thread: Thread, rpid: Rpid, liked: bool) -> Request {
        Request::post(API, "/x/v2/reply/action")
            .field("oid", thread.oid)
            .field("type", thread.kind)
            .field("rpid", rpid)
            .field("action", u8::from(liked))
    }

    #[must_use]
    pub fn delete_comment(thread: Thread, rpid: Rpid) -> Request {
        Request::post(API, "/x/v2/reply/del")
            .field("oid", thread.oid)
            .field("type", thread.kind)
            .field("rpid", rpid)
    }

    #[must_use]
    pub fn suggestions(term: &str) -> Request {
        Request::get("https://s.search.bilibili.com", "/main/suggest")
            .param("term", term)
            .query(&[("main_ver", "v1"), ("highlight", "")])
    }

    #[must_use]
    pub fn dynamic(id: &str) -> Request {
        Request::get(API, "/x/polymer/web-dynamic/v1/detail")
            .param("id", id)
            .query(&[
                ("timezone_offset", "-480"),
                ("features", DYNAMIC_FEATURES),
                ("web_location", "333.1330"),
            ])
            .referer(DYNAMIC_SITE)
    }

    #[must_use]
    pub fn like_dynamic(id: &str, liked: bool) -> Request {
        Request::post(API, "/x/dynamic/feed/dyn/thumb")
            .json(json!({
                "dyn_id_str": id,
                "up": if liked { 1 } else { 2 },
                "spmid": "333.1365.0.0",
            }))
            .origin(DYNAMIC_SITE)
            .referer(DYNAMIC_SITE)
    }

    #[must_use]
    pub fn post_dynamic(
        me: Mid,
        text: &str,
        forwarding: Option<&str>,
        now: u64,
        salt: u32,
    ) -> Request {
        let scene = if forwarding.is_some() { 4 } else { 1 };
        let mut body = json!({
            "dyn_req": {
                "content": { "contents": [{ "raw_text": text, "type": 1, "biz_id": "" }] },
                "scene": scene,
                "attach_card": null,
                "upload_id": format!("{me}_{now}_{salt}"),
                "meta": { "app_meta": { "from": "create.dynamic.web", "mobi_app": "web" } },
            }
        });
        if let Some(id) = forwarding {
            body["web_repost_src"] = json!({ "dyn_id_str": id });
        }
        Request::post(API, "/x/dynamic/feed/create/dyn")
            .query(&[
                ("platform", "web"),
                (
                    "x-bili-device-req-json",
                    r#"{"platform":"web","device":"pc"}"#,
                ),
                ("x-bili-web-req-json", r#"{"spm_id":"333.999"}"#),
            ])
            .json(body)
            .origin(DYNAMIC_SITE)
            .referer(DYNAMIC_SITE)
    }

    #[must_use]
    pub fn conversations(end_ts: Option<i64>) -> Request {
        let request = Request::get(VC, "/session_svr/v1/session_svr/get_sessions")
            .query(&[
                ("session_type", "1"),
                ("group_fold", "1"),
                ("unfollow_fold", "0"),
                ("sort_rule", "2"),
                ("build", "0"),
                ("mobi_app", "web"),
            ])
            .referer(MESSAGE_SITE);
        match end_ts {
            Some(end) => request.param("end_ts", end),
            None => request,
        }
    }

    #[must_use]
    pub fn user_cards(mids: &[Mid]) -> Request {
        let joined = mids
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        Request::get(VC, "/account/v1/user/cards")
            .param("uids", joined)
            .query(&[("build", "0"), ("mobi_app", "web")])
            .referer(MESSAGE_SITE)
    }

    #[must_use]
    pub fn chat(talker: Mid, kind: u32, older_than: Option<u64>) -> Request {
        let request = Request::get(VC, "/svr_sync/v1/svr_sync/fetch_session_msgs")
            .param("talker_id", talker)
            .param("session_type", kind)
            .query(&[
                ("size", "30"),
                ("sender_device_id", "1"),
                ("build", "0"),
                ("mobi_app", "web"),
            ])
            .referer(MESSAGE_SITE);
        match older_than {
            Some(seqno) => request.param("end_seqno", seqno),
            None => request.query(&[("begin_seqno", "0")]),
        }
    }

    #[must_use]
    pub fn read_chat(talker: Mid, kind: u32, seqno: u64) -> Request {
        Request::post(VC, "/session_svr/v1/session_svr/update_ack")
            .csrf(Csrf::FormAndToken)
            .field("talker_id", talker)
            .field("session_type", kind)
            .field("ack_seqno", seqno)
            .form(&[("build", "0"), ("mobi_app", "web")])
            .origin(MESSAGE_SITE)
            .referer(MESSAGE_SITE)
    }

    #[must_use]
    pub fn send_message(me: Mid, talker: Mid, text: &str, device: &str, now: u64) -> Request {
        Request::post(VC, "/web_im/v1/web_im/send_msg")
            .csrf(Csrf::FormAndToken)
            .param("w_sender_uid", me)
            .param("w_receiver_id", talker)
            .param("w_dev_id", device)
            .wbi()
            .field("msg[sender_uid]", me)
            .field("msg[receiver_id]", talker)
            .form(&[
                ("msg[receiver_type]", "1"),
                ("msg[msg_type]", "1"),
                ("msg[msg_status]", "0"),
                ("msg[new_face_version]", "0"),
                ("from_firework", "0"),
                ("build", "0"),
                ("mobi_app", "web"),
            ])
            .field("msg[dev_id]", device)
            .field("msg[timestamp]", now)
            .field("msg[content]", json!({ "content": text }).to_string())
            .origin(MESSAGE_SITE)
            .referer(MESSAGE_SITE)
    }

    #[must_use]
    pub fn unread() -> Request {
        Request::get(API, "/x/msgfeed/unread")
            .query(&[
                ("build", "0"),
                ("mobi_app", "web"),
                ("web_location", "333.1365"),
            ])
            .referer(MESSAGE_SITE)
    }

    #[must_use]
    pub fn notices(kind: crate::message::NoticeKind, cursor: Option<(u64, i64)>) -> Request {
        use crate::message::NoticeKind;
        let (path, time) = match kind {
            NoticeKind::Reply => ("/x/msgfeed/reply", "reply_time"),
            NoticeKind::Mention => ("/x/msgfeed/at", "at_time"),
            NoticeKind::Like => ("/x/msgfeed/like", "like_time"),
        };
        let request = Request::get(API, path)
            .query(&[
                ("platform", "web"),
                ("build", "0"),
                ("mobi_app", "web"),
                ("web_location", "333.40164"),
            ])
            .referer(MESSAGE_SITE);
        match cursor {
            Some((id, at)) => request.param("id", id).param(time, at),
            None => request,
        }
    }

    #[must_use]
    pub fn room_info(room: RoomId) -> Request {
        Request::get(LIVE, "/xlive/web-room/v1/index/getInfoByRoom")
            .param("room_id", room)
            .referer(format!("{LIVE_SITE}{room}"))
    }

    #[must_use]
    pub fn room_play(room: RoomId, qn: Option<u32>) -> Request {
        Request::get(LIVE, "/xlive/web-room/v2/index/getRoomPlayInfo")
            .param("room_id", room)
            .query(&[
                ("protocol", "0,1"),
                ("format", "0,1,2"),
                ("codec", "0,1"),
                ("platform", "web"),
                ("ptype", "8"),
                ("dolby", "5"),
                ("panorama", "1"),
                ("web_location", "444.8"),
            ])
            .param("qn", qn.unwrap_or(10000))
            .wbi()
            .referer(format!("{LIVE_SITE}{room}"))
    }

    #[must_use]
    pub fn danmu_info(room: RoomId) -> Request {
        Request::get(LIVE, "/xlive/web-room/v1/index/getDanmuInfo")
            .param("id", room)
            .query(&[("type", "0"), ("web_location", "444.8")])
            .wbi()
            .referer(format!("{LIVE_SITE}{room}"))
    }

    #[must_use]
    pub fn send_live(room: RoomId, text: &str, now: u64) -> Request {
        Request::post(LIVE, "/msg/send")
            .csrf(Csrf::FormAndToken)
            .query(&[("web_location", "444.8")])
            .wbi()
            .form(&[
                ("bubble", "0"),
                ("color", "16777215"),
                ("mode", "1"),
                ("room_type", "0"),
                ("jumpfrom", "0"),
                ("reply_mid", "0"),
                ("reply_attr", "0"),
                ("replay_dmid", ""),
                ("statistics", WEB_STATISTICS),
                ("fontsize", "25"),
            ])
            .field("msg", text)
            .field("rnd", now)
            .field("roomid", room)
            .origin(LIVE_SITE)
            .referer(format!("{LIVE_SITE}{room}"))
    }

    #[must_use]
    pub fn enter_room(room: RoomId) -> Request {
        Request::post(LIVE, "/xlive/web-room/v1/index/roomEntryAction")
            .csrf(Csrf::Query)
            .field("room_id", room)
            .form(&[("platform", "pc")])
            .referer(format!("{LIVE_SITE}{room}"))
    }

    #[must_use]
    pub fn resolve_short(code: &str) -> Request {
        Request::get("https://b23.tv", &format!("/{code}"))
    }
}
