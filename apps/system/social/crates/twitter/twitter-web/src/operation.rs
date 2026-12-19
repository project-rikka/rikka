use serde_json::{Map, Value, json};

pub const GRAPHQL_BASE: &str = "https://x.com/i/api/graphql";
pub const CHAT_GRAPHQL_BASE: &str = "https://api.x.com/graphql";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Query,
    Mutation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Provided {
    Nothing,
    LoggedIn,
    Profile,
    Typeahead,
    Composer,
    Timeline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endpoint {
    Web,
    Chat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operation {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: Kind,
    pub endpoint: Endpoint,
    provided: Provided,
}

const fn query(id: &'static str, name: &'static str, provided: Provided) -> Operation {
    Operation {
        id,
        name,
        kind: Kind::Query,
        endpoint: Endpoint::Web,
        provided,
    }
}

const fn mutation(id: &'static str, name: &'static str, provided: Provided) -> Operation {
    Operation {
        id,
        name,
        kind: Kind::Mutation,
        endpoint: Endpoint::Web,
        provided,
    }
}

const fn chat(id: &'static str, name: &'static str, kind: Kind) -> Operation {
    Operation {
        id,
        name,
        kind,
        endpoint: Endpoint::Chat,
        provided: Provided::Nothing,
    }
}

const LOGGED_IN: &str = "__relay_internal__pv__xclientsfeaturesappviewerisloggedinrelayprovider";

const COMPOSER_FLAGS: [(&str, bool); 9] = [
    (LOGGED_IN, true),
    (
        "__relay_internal__pv__replydownvoteenabledrelayprovider",
        false,
    ),
    (
        "__relay_internal__pv__xclientsfeaturestweetcomponentspostctapostctafetchenabledrelayprovider",
        false,
    ),
    (
        "__relay_internal__pv__xclientsfeaturestweetcomponentsgrokanalyzepostrelayprovider",
        false,
    ),
    (
        "__relay_internal__pv__xclientsfeaturestranslationgroktranslatedpostenabledrelayprovider",
        false,
    ),
    (
        "__relay_internal__pv__xclientsfeaturestranslationnoteautotranslationenabledrelayprovider",
        false,
    ),
    (
        "__relay_internal__pv__composerv2enabledrelayprovider",
        false,
    ),
    (
        "__relay_internal__pv__xclientsfeaturestweetliveeventpostcontextliveeventpostcontextenabledrelayprovider",
        false,
    ),
    (
        "__relay_internal__pv__xclientsfeaturestweetsportspostcontextenabledrelayprovider",
        false,
    ),
];

const TIMELINE_EXTRA: (&str, bool) = (
    "__relay_internal__pv__timelineuserbioautotranslationrelayprovider",
    false,
);

const PROFILE_EXTRA: (&str, bool) = (
    "__relay_internal__pv__xclientsfeaturesappviewercansendmoneyrelayprovider",
    false,
);

const TYPEAHEAD_EXTRA: (&str, bool) = (
    "__relay_internal__pv__typeaheadsportsenabledrelayprovider",
    false,
);

pub(crate) const HOME_TIMELINE: Operation =
    query("tj7MjXSJlkhQxs0kVJHQWw", "HomeTimeline", Provided::Timeline);
pub(crate) const HOME_LATEST_TIMELINE: Operation = query(
    "v-bJr1fjwzF5WwK85Z-Tqg",
    "HomeLatestTimelineQuery",
    Provided::Timeline,
);
pub(crate) const TWEET_DETAIL: Operation =
    query("SOkWoi8eL9IQW0dw1Z0Pjg", "TweetDetail", Provided::Timeline);
pub(crate) const TWEET_RESULT: Operation = query(
    "xBkKE4nKrQakPeV3-kd3Kg",
    "TweetResultByRestId",
    Provided::Timeline,
);
pub(crate) const USER_BY_SCREEN_NAME: Operation = query(
    "BKJFtpkeMOWKyNLeHcdMiQ",
    "UserByScreenName",
    Provided::Profile,
);
pub(crate) const USERS_BY_REST_IDS: Operation = query(
    "5MkrwLoPkm7LFTsSeTK9Dw",
    "UsersByRestIds",
    Provided::Nothing,
);
pub(crate) const USER_TWEETS: Operation =
    query("y0CVHcOwo3uyyrOSecoclw", "UserTweets", Provided::Timeline);
pub(crate) const USER_REPLIES: Operation = query(
    "8xj652xnt6ItZ0sCdh6ulQ",
    "UserRepliesTimeline",
    Provided::Timeline,
);
pub(crate) const USER_PHOTOS: Operation = query(
    "2YqvvuCx19cfJeSPwWT-4A",
    "UserPhotoTimeline",
    Provided::Timeline,
);
pub(crate) const USER_VIDEOS: Operation = query(
    "KTNK3Geqo1tPTyoESPgGrg",
    "UserVideoTimeline",
    Provided::Timeline,
);
pub(crate) const LIKES: Operation =
    query("7sult8ldoqmg6jZxIyoJLA", "likesQuery", Provided::Timeline);
pub(crate) const FOLLOWERS: Operation = query(
    "dpdULNB7P2XXGiidqOlW2Q",
    "followersQuery",
    Provided::Timeline,
);
pub(crate) const FOLLOWING: Operation = query(
    "QE4vP96tIQFN973CWjqHdA",
    "followingQuery",
    Provided::Timeline,
);
pub(crate) const SEARCH: Operation = query(
    "9gE3mcwUMBahNHFklwCUDA",
    "SearchByRawQuery",
    Provided::Timeline,
);
pub(crate) const EXPLORE_TRENDS: Operation = query(
    "QGN26u2vHHVtupmOHS5V9g",
    "exploreTrendsQuery",
    Provided::Timeline,
);
pub(crate) const EXPLORE_FOR_YOU: Operation = query(
    "krdpWMgloxzcUXzv7I1aEQ",
    "exploreForYouQuery",
    Provided::Timeline,
);
pub(crate) const GENERIC_TIMELINE: Operation = query(
    "qYL49waf3FN_4swP07tIdA",
    "genericTimelineQuery",
    Provided::Timeline,
);
pub(crate) const NOTIFICATIONS: Operation = query(
    "CGxl7qPLAxb3KWdepm69jg",
    "NotificationsTimeline",
    Provided::Timeline,
);
pub(crate) const BOOKMARKS: Operation = query(
    "H8fbyXUuihgv28taXPRdvA",
    "BookmarkTimeline",
    Provided::Timeline,
);
pub(crate) const LIST_TIMELINE: Operation =
    query("A2oN3pg7c6CS-MPnHj_ktQ", "ListTimeline", Provided::Timeline);
pub(crate) const LISTS_MANAGEMENT: Operation = query(
    "kB_f8tNGLyyMlLIKOADajQ",
    "listsManagementQuery",
    Provided::Timeline,
);
pub(crate) const USER_LISTS: Operation = query(
    "OeKG1Xb_nO1GJ-89OA-I9g",
    "userListsQuery",
    Provided::Timeline,
);
pub(crate) const LIST_BY_ID: Operation = query(
    "3EBi4CX6R3CZWVAwPXlJQQ",
    "ListByIdQuery",
    Provided::LoggedIn,
);
pub(crate) const LIST_MEMBERS: Operation = query(
    "w5fTLlyLpC2T3hSNb89JIg",
    "listMembersQuery",
    Provided::Timeline,
);
pub(crate) const FAVORITERS: Operation = query(
    "vNTR5Cfn7fIecHDW3PsbYw",
    "tweetFavoritersQuery",
    Provided::Timeline,
);
pub(crate) const RETWEETERS: Operation = query(
    "lapp9KVxZxb6UWDv5B58yA",
    "tweetRetweetersQuery",
    Provided::Timeline,
);
pub(crate) const TYPEAHEAD: Operation = query(
    "7Xv81oWSL38x1sKowoUToA",
    "globalSearchTypeaheadQuery",
    Provided::Typeahead,
);
pub(crate) const BADGE_COUNTS: Operation = query(
    "44jSdcLLVhIoTe3bkLZ_zA",
    "fetchNotificationBadgeCountsQuery",
    Provided::Nothing,
);

pub(crate) const CREATE_TWEET: Operation =
    mutation("6RZkBTvi5m6wHTjLwhrE4Q", "CreateTweet", Provided::Composer);
pub(crate) const CREATE_NOTE_TWEET: Operation = mutation(
    "ZVwYoQARqnxeLYfdsiT8Rg",
    "createTweetNoteTweetMutation",
    Provided::Composer,
);
pub(crate) const DELETE_TWEET: Operation =
    mutation("VaenaVgh5q5ih7kvyVjgtg", "DeleteTweet", Provided::Nothing);
pub(crate) const FAVORITE: Operation =
    mutation("gWHQmsY1Atd_XuOoMR2v5A", "FavoriteTweet", Provided::Nothing);
pub(crate) const UNFAVORITE: Operation = mutation(
    "jd_5MSDRzKH4MJ3c4BmrqQ",
    "likeButtonControlUnfavoriteMutation",
    Provided::Nothing,
);
pub(crate) const RETWEET: Operation =
    mutation("lBRHQaQKWQwF0eaGzH209w", "CreateRetweet", Provided::Nothing);
pub(crate) const UNRETWEET: Operation = mutation(
    "TSIYEnua4u_yleM5nrWzFw",
    "retweetButtonUnretweetMutation",
    Provided::Nothing,
);
pub(crate) const BOOKMARK_ADD: Operation =
    mutation("9559L3Eb62SZndMSVHIeNw", "BookmarkAdd", Provided::Nothing);
pub(crate) const BOOKMARK_DELETE: Operation = mutation(
    "jTTS9lZmxUq-eYwmY8pHiA",
    "BookmarkDelete",
    Provided::Nothing,
);
pub(crate) const LIST_MEMBER_ADD: Operation =
    mutation("1ImNJfOJfeJO38c5zFAHAw", "ListMemberAdd", Provided::Nothing);
pub(crate) const LIST_MEMBER_REMOVE: Operation = mutation(
    "yI4F-0PJwTaQ6tTZp4_Ihg",
    "setListMembershipRemoveMutation",
    Provided::Nothing,
);
pub(crate) const LIST_SUBSCRIBE: Operation = mutation(
    "QCHV76ANSIw7NTy_BEXHWg",
    "followListButtonSubscribeMutation",
    Provided::LoggedIn,
);
pub(crate) const LIST_UNSUBSCRIBE: Operation = mutation(
    "ciieh9xT_MeVmiGVqV9Lig",
    "followListButtonUnsubscribeMutation",
    Provided::Nothing,
);
pub(crate) const LIST_CREATE: Operation =
    mutation("9d6_dTDyltj5TuLisOCezQ", "ListCreate", Provided::LoggedIn);
pub(crate) const NOTIFICATIONS_SEEN: Operation = mutation(
    "qjVBYvf1WsIVu0SsR3jW_Q",
    "useReportNotificationsSeenMutation",
    Provided::Nothing,
);

pub(crate) const CHAT_INITIAL_PAGE: Operation = chat(
    "_jHcigOlikd12C1d1JBFdw",
    "GetInitialXChatPageQuery",
    Kind::Query,
);
pub(crate) const CHAT_INBOX_PAGE: Operation = chat(
    "51X8VHbcAYaFekAZEoIjew",
    "GetInboxPageRequestQuery",
    Kind::Query,
);
pub(crate) const CHAT_EVENTS_PAGE: Operation = chat(
    "4ycZci90oaiMC69_0mxl2w",
    "GetMessageEventsPageQuery",
    Kind::Query,
);
pub(crate) const CHAT_CONVERSATION_PAGE: Operation = chat(
    "GX9ZijkxG8AqRMQVD7hMnQ",
    "GetConversationPageQuery",
    Kind::Query,
);
pub(crate) const CHAT_PUBLIC_KEYS: Operation =
    chat("HIwyQ-9IDLYpr4GBCvbU2w", "GetPublicKeysQuery", Kind::Query);
pub(crate) const CHAT_USERS: Operation = chat(
    "o1KTamQTcmgk9_UloGqojg",
    "GetUsersByIdsForXChat",
    Kind::Query,
);
pub(crate) const CHAT_TYPEAHEAD: Operation =
    chat("vfaTJIMy0ZOGnbSfxAY3qA", "TypeaheadXChatQuery", Kind::Query);
pub(crate) const CHAT_SEND_MESSAGE: Operation = chat(
    "TWRPP7gnKwV_R8-tE-Dd3Q",
    "SendMessageCreateMutation",
    Kind::Mutation,
);
pub(crate) const CHAT_SEND_EVENT: Operation = chat(
    "G7WwJGKvTBVb-BXhZNSVMw",
    "SendMessageEventMutation",
    Kind::Mutation,
);
pub(crate) const CHAT_ADD_KEYS: Operation = chat(
    "yuYHCP0i1Q0-vEoUX4EnwA",
    "AddEncryptedConversationKeysMutation",
    Kind::Mutation,
);

impl Operation {
    #[must_use]
    pub fn path(&self) -> String {
        match self.endpoint {
            Endpoint::Web => format!("/i/api/graphql/{}/{}", self.id, self.name),
            Endpoint::Chat => format!("/graphql/{}/{}", self.id, self.name),
        }
    }

    #[must_use]
    pub fn url(&self) -> String {
        let base = match self.endpoint {
            Endpoint::Web => GRAPHQL_BASE,
            Endpoint::Chat => CHAT_GRAPHQL_BASE,
        };
        format!("{base}/{}/{}", self.id, self.name)
    }

    fn flags(&self) -> Vec<(&'static str, bool)> {
        match self.provided {
            Provided::Nothing => Vec::new(),
            Provided::LoggedIn => vec![(LOGGED_IN, true)],
            Provided::Profile => vec![PROFILE_EXTRA, (LOGGED_IN, true)],
            Provided::Typeahead => vec![TYPEAHEAD_EXTRA, (LOGGED_IN, true)],
            Provided::Composer => COMPOSER_FLAGS.to_vec(),
            Provided::Timeline => {
                let mut flags = COMPOSER_FLAGS.to_vec();
                flags.push(TIMELINE_EXTRA);
                flags
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GraphqlRequest {
    pub operation: Operation,
    pub variables: Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

impl GraphqlRequest {
    #[must_use]
    pub fn new(operation: Operation, variables: Value) -> GraphqlRequest {
        let mut variables = match variables {
            Value::Object(map) => map,
            _ => Map::new(),
        };
        variables.retain(|_, value| !value.is_null());
        for (name, value) in operation.flags() {
            variables.insert(name.to_owned(), Value::Bool(value));
        }
        GraphqlRequest {
            operation,
            variables: Value::Object(variables),
        }
    }

    #[must_use]
    pub fn method(&self) -> Method {
        match (self.operation.endpoint, self.operation.kind) {
            (Endpoint::Web, Kind::Query) => Method::Get,
            (Endpoint::Web, Kind::Mutation) | (Endpoint::Chat, _) => Method::Post,
        }
    }

    #[must_use]
    pub fn url(&self) -> String {
        match self.method() {
            Method::Get => format!(
                "{}?variables={}",
                self.operation.url(),
                encode_component(&self.variables.to_string())
            ),
            Method::Post => self.operation.url(),
        }
    }

    #[must_use]
    pub fn body(&self) -> Option<Value> {
        match self.method() {
            Method::Get => None,
            Method::Post => Some(match self.operation.endpoint {
                Endpoint::Web => json!({
                    "queryId": self.operation.id,
                    "variables": self.variables,
                }),
                Endpoint::Chat => json!({ "variables": self.variables }),
            }),
        }
    }
}

#[must_use]
pub fn encode_component(text: &str) -> String {
    percent_encoding::utf8_percent_encode(text, COMPONENT).to_string()
}

const COMPONENT: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');
