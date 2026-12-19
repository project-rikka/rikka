use std::path::PathBuf;

use crate::id::{MediaId, TweetId};

pub const POST_LIMIT: usize = 280;
pub const LONG_POST_LIMIT: usize = 25_000;
pub const MEDIA_LIMIT: usize = 4;
pub const POLL_CHOICES: std::ops::RangeInclusive<usize> = 2..=4;
pub const POLL_CHOICE_LIMIT: usize = 25;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    pub text: String,
    pub reply_to: Option<TweetId>,
    pub quote: Option<String>,
    pub media: Vec<Attachment>,
    pub poll: Option<PollDraft>,
    pub audience: ReplyAudience,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    pub path: PathBuf,
    pub alt: String,
    pub uploaded: Option<MediaId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PollDraft {
    pub choices: Vec<String>,
    pub minutes: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ReplyAudience {
    #[default]
    Everyone,
    Following,
    Verified,
    Mentioned,
}

impl ReplyAudience {
    pub const ALL: [ReplyAudience; 4] = [
        ReplyAudience::Everyone,
        ReplyAudience::Following,
        ReplyAudience::Verified,
        ReplyAudience::Mentioned,
    ];

    #[must_use]
    pub fn policy(self) -> Option<&'static str> {
        match self {
            ReplyAudience::Everyone => None,
            ReplyAudience::Following => Some("Community"),
            ReplyAudience::Verified => Some("Verified"),
            ReplyAudience::Mentioned => Some("ByInvitation"),
        }
    }
}

const URL_WEIGHT: usize = 23;

#[must_use]
pub fn weighted_length(text: &str) -> usize {
    let mut length = 0;
    let mut skip_until = 0;
    for (start, piece) in rikka_text_unicode::graphemes(text) {
        if start < skip_until {
            continue;
        }
        if (start == 0 || text[..start].ends_with(char::is_whitespace))
            && let Some(url_length) = url_at(&text[start..])
        {
            length += URL_WEIGHT;
            skip_until = start + url_length;
            continue;
        }
        length += if piece.chars().all(is_light) {
            piece.chars().count()
        } else {
            2
        };
    }
    length
}

fn url_at(text: &str) -> Option<usize> {
    let rest = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"))?;
    let scheme = text.len() - rest.len();
    let end = rest
        .find(|character: char| character.is_whitespace())
        .unwrap_or(rest.len());
    (end > 0).then_some(scheme + end)
}

fn is_light(character: char) -> bool {
    matches!(u32::from(character),
        0x0000..=0x10FF | 0x2000..=0x200D | 0x2010..=0x201F | 0x2032..=0x2037)
}

impl Draft {
    #[must_use]
    pub fn length(&self) -> usize {
        weighted_length(&self.text)
    }

    #[must_use]
    pub fn is_sendable(&self, limit: usize) -> bool {
        let filled = !self.text.trim().is_empty() || !self.media.is_empty();
        let poll_ready = self.poll.as_ref().is_none_or(|poll| {
            POLL_CHOICES.contains(&poll.choices.len())
                && poll.choices.iter().all(|choice| {
                    !choice.trim().is_empty() && choice.chars().count() <= POLL_CHOICE_LIMIT
                })
        });
        filled && poll_ready && self.length() <= limit
    }
}
