use serde::Deserialize;
use social_kit::Rich;

use super::{Illust, Novel, WireIllust, WireNovel, nullable};
use crate::ids::UserId;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct User {
    pub id: UserId,
    pub name: String,
    pub account: String,
    pub avatar: Option<String>,
    pub followed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub user: User,
    pub comment: Rich,
    pub background: Option<String>,
    pub webpage: Option<String>,
    pub twitter: Option<String>,
    pub region: Option<String>,
    pub illusts: u32,
    pub manga: u32,
    pub novels: u32,
    pub illust_series: u32,
    pub novel_series: u32,
    pub following: u32,
    pub bookmarks: u32,
    pub premium: bool,
    pub blocking: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserPreview {
    pub user: User,
    pub illusts: Vec<Illust>,
    pub novels: Vec<Novel>,
    pub muted: bool,
}

#[derive(Debug, Default, Deserialize)]
struct WireAvatar {
    #[serde(default, deserialize_with = "nullable")]
    medium: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct WireUser {
    #[serde(default, deserialize_with = "nullable")]
    id: u64,
    #[serde(default, deserialize_with = "nullable")]
    name: String,
    #[serde(default, deserialize_with = "nullable")]
    account: String,
    #[serde(default, deserialize_with = "nullable")]
    profile_image_urls: WireAvatar,
    #[serde(default, deserialize_with = "nullable")]
    is_followed: bool,
    #[serde(default, deserialize_with = "nullable")]
    comment: String,
    #[serde(default, deserialize_with = "nullable")]
    is_access_blocking_user: bool,
}

impl From<WireUser> for User {
    fn from(wire: WireUser) -> User {
        User {
            id: UserId::new(wire.id),
            name: wire.name,
            account: wire.account,
            avatar: wire.profile_image_urls.medium.filter(|url| !url.is_empty()),
            followed: wire.is_followed,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct WireProfile {
    #[serde(default, deserialize_with = "nullable")]
    webpage: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    region: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    total_follow_users: u32,
    #[serde(default, deserialize_with = "nullable")]
    total_illusts: u32,
    #[serde(default, deserialize_with = "nullable")]
    total_manga: u32,
    #[serde(default, deserialize_with = "nullable")]
    total_novels: u32,
    #[serde(default, deserialize_with = "nullable")]
    total_illust_series: u32,
    #[serde(default, deserialize_with = "nullable")]
    total_novel_series: u32,
    #[serde(default, deserialize_with = "nullable")]
    total_illust_bookmarks_public: u32,
    #[serde(default, deserialize_with = "nullable")]
    background_image_url: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    twitter_url: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    is_premium: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireUserDetail {
    user: WireUser,
    #[serde(default, deserialize_with = "nullable")]
    profile: WireProfile,
}

impl From<WireUserDetail> for Profile {
    fn from(wire: WireUserDetail) -> Profile {
        let comment = Rich::linked(wire.user.comment.trim());
        let blocking = wire.user.is_access_blocking_user;
        let profile = wire.profile;
        let present = |text: Option<String>| text.filter(|text| !text.trim().is_empty());
        Profile {
            user: User::from(wire.user),
            comment,
            background: present(profile.background_image_url),
            webpage: present(profile.webpage),
            twitter: present(profile.twitter_url),
            region: present(profile.region),
            illusts: profile.total_illusts,
            manga: profile.total_manga,
            novels: profile.total_novels,
            illust_series: profile.total_illust_series,
            novel_series: profile.total_novel_series,
            following: profile.total_follow_users,
            bookmarks: profile.total_illust_bookmarks_public,
            premium: profile.is_premium,
            blocking,
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireUserPreview {
    user: WireUser,
    #[serde(default, deserialize_with = "nullable")]
    illusts: Vec<WireIllust>,
    #[serde(default, deserialize_with = "nullable")]
    novels: Vec<WireNovel>,
    #[serde(default, deserialize_with = "nullable")]
    is_muted: bool,
}

impl From<WireUserPreview> for UserPreview {
    fn from(wire: WireUserPreview) -> UserPreview {
        UserPreview {
            user: User::from(wire.user),
            illusts: wire
                .illusts
                .into_iter()
                .map(Illust::from)
                .filter(|illust| illust.visible)
                .collect(),
            novels: wire
                .novels
                .into_iter()
                .map(Novel::from)
                .filter(|novel| novel.visible)
                .collect(),
            muted: wire.is_muted,
        }
    }
}
