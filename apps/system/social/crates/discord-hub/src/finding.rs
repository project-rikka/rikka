use discord_core::{Bond, ChannelId, ChannelKind, RailItem, SpaceId, UserId};

use crate::account::LinkedAccount;

const SHOWN: usize = 20;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Goal {
    Space(SpaceId),
    Channel(Option<SpaceId>, ChannelId),
    User(UserId),
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub(crate) goal: Goal,
    pub name: String,
    pub(crate) within: Option<String>,
    rank: (u8, usize),
}

pub fn search(linked: &LinkedAccount, query: &str) -> Vec<Hit> {
    let query = query.trim().to_lowercase();
    let mut hits: Vec<Hit> = Vec::new();
    for item in linked.rail() {
        let spaces = match item {
            RailItem::Space(space) => vec![space],
            RailItem::Folder { spaces, .. } => spaces,
        };
        for space in spaces {
            if let Some(rank) = rank(&space.name, &query, 2) {
                hits.push(Hit {
                    goal: Goal::Space(space.id),
                    name: space.name.clone(),
                    within: None,
                    rank,
                });
            }
            for section in linked.sections(&space.id) {
                for row in section.rows {
                    let channel = row.channel;
                    if !channel.kind.holds_messages() {
                        continue;
                    }
                    if let Some(rank) = rank(&channel.name, &query, 1) {
                        hits.push(Hit {
                            goal: Goal::Channel(Some(space.id), channel.id),
                            name: format!("#{}", channel.name),
                            within: Some(space.name.clone()),
                            rank,
                        });
                    }
                }
            }
        }
    }
    for direct in linked.directs() {
        let title = linked.channel_title(direct);
        if let Some(rank) = rank(&title, &query, 0) {
            hits.push(Hit {
                goal: Goal::Channel(None, direct.id),
                name: match direct.kind {
                    ChannelKind::Group => title,
                    _ => format!("@{title}"),
                },
                within: None,
                rank,
            });
        }
    }
    for friend in linked.friends() {
        if friend.bond != Bond::Friend || linked.direct_with(&friend.user).is_some() {
            continue;
        }
        let Some(user) = linked.user(&friend.user) else {
            continue;
        };
        let name = friend
            .nickname
            .clone()
            .filter(|nickname| !nickname.is_empty())
            .unwrap_or_else(|| user.name().to_owned());
        if let Some(rank) = rank(&name, &query, 0).or_else(|| rank(&user.handle, &query, 0)) {
            hits.push(Hit {
                goal: Goal::User(friend.user),
                name: format!("@{name}"),
                within: None,
                rank,
            });
        }
    }
    hits.sort_by_key(|hit| hit.rank);
    hits.truncate(SHOWN);
    hits
}

fn rank(name: &str, query: &str, kind: u8) -> Option<(u8, usize)> {
    if query.is_empty() {
        return None;
    }
    let name = name.to_lowercase();
    let at = name.find(query)?;
    let starts = at == 0 || !name[..at].ends_with(char::is_alphanumeric);
    Some((u8::from(!starts) * 3 + kind, name.len()))
}
