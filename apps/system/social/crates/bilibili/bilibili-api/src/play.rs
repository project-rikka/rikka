use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::ids::Cid;
use crate::json::Fields;

pub const PLAY_REFERER: &str = "https://www.bilibili.com/";
const PEER_HOSTS: [&str; 4] = [
    ".mcdn.bilivideo",
    "szbdyd.com",
    ".edge.mountaintoys.cn",
    "pcdn",
];
const DEADLINE_MARGIN: u64 = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Codec {
    Avc,
    Hevc,
    Av1,
}

impl Codec {
    pub const ALL: [Codec; 3] = [Codec::Avc, Codec::Hevc, Codec::Av1];

    fn from_id(id: u64, codecs: &str) -> Option<Codec> {
        match (id, codecs.split('.').next().unwrap_or_default()) {
            (7, _) | (_, "avc1") => Some(Codec::Avc),
            (12, _) | (_, "hev1" | "hvc1") => Some(Codec::Hevc),
            (13, _) | (_, "av01") => Some(Codec::Av1),
            _ => None,
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Codec::Avc => "AVC",
            Codec::Hevc => "HEVC",
            Codec::Av1 => "AV1",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Locked {
    SignIn,
    Premium,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Quality {
    pub qn: u32,
    pub locked: Option<Locked>,
}

impl Quality {
    #[must_use]
    pub fn label(qn: u32) -> &'static str {
        match qn {
            6 => "240p",
            16 => "360p",
            32 => "480p",
            64 => "720p",
            74 => "720p60",
            80 => "1080p",
            100 => "AI 1080p",
            112 => "1080p+",
            116 => "1080p60",
            120 => "4K",
            125 => "HDR",
            126 => "Dolby Vision",
            127 => "8K",
            _ => "",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Source {
    pub urls: Vec<String>,
}

impl Source {
    fn from_json(value: &Value) -> Source {
        let primary = [
            value.text("base_url"),
            value.text("baseUrl"),
            value.text("url"),
        ]
        .into_iter()
        .find(|url| !url.is_empty());
        let backups = match value.items("backup_url") {
            [] => value.items("backupUrl"),
            backups => backups,
        };
        let mut urls: Vec<String> = primary
            .into_iter()
            .chain(
                backups
                    .iter()
                    .filter_map(|url| url.as_str().map(str::to_owned)),
            )
            .map(|url| crate::json::picture(&url))
            .collect();
        urls.dedup();
        urls.sort_by_key(|url| is_peer(url));
        Source { urls }
    }

    #[must_use]
    pub fn best(&self) -> Option<&str> {
        self.urls.first().map(String::as_str)
    }

    #[must_use]
    pub fn is_stale(&self) -> bool {
        let Some(deadline) = self.best().and_then(deadline) else {
            return false;
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        now + DEADLINE_MARGIN >= deadline
    }
}

fn is_peer(url: &str) -> bool {
    let host = url::Url::parse(url).ok().and_then(|parsed| {
        let host = parsed.host_str()?.to_owned();
        Some((host, parsed.port().is_some()))
    });
    match host {
        Some((host, port)) => {
            port || PEER_HOSTS.iter().any(|peer| host.contains(peer))
                || host.parse::<std::net::IpAddr>().is_ok()
        }
        None => true,
    }
}

fn deadline(url: &str) -> Option<u64> {
    url::Url::parse(url)
        .ok()?
        .query_pairs()
        .find(|(name, _)| name == "deadline")
        .and_then(|(_, value)| value.parse().ok())
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct VideoTrack {
    pub qn: u32,
    pub codec: Codec,
    pub source: Source,
    pub bandwidth: u64,
    pub width: u32,
    pub height: u32,
    pub frame_rate: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sound {
    Standard,
    Dolby,
    Lossless,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AudioTrack {
    pub id: u32,
    pub sound: Sound,
    pub source: Source,
    pub bandwidth: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PlayInfo {
    pub cid: Cid,
    pub qualities: Vec<Quality>,
    pub videos: Vec<VideoTrack>,
    pub audios: Vec<AudioTrack>,
    pub progressive: Option<Source>,
    pub duration: Duration,
    pub resume: Option<Duration>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pick<'a> {
    pub video: &'a VideoTrack,
    pub audio: Option<&'a AudioTrack>,
}

impl PlayInfo {
    pub fn from_json(cid: Cid, value: &Value) -> crate::Result<PlayInfo> {
        let dash = value.at("dash");
        let videos: Vec<VideoTrack> = dash
            .items("video")
            .iter()
            .filter_map(|track| {
                let codec = Codec::from_id(track.number("codecid"), &track.text("codecs"))?;
                let source = Source::from_json(track);
                source.best()?;
                Some(VideoTrack {
                    qn: track.number("id") as u32,
                    codec,
                    source,
                    bandwidth: track.number("bandwidth"),
                    width: track.number("width") as u32,
                    height: track.number("height") as u32,
                    frame_rate: match track.text("frame_rate") {
                        rate if rate.is_empty() => track.text("frameRate"),
                        rate => rate,
                    },
                })
            })
            .collect();
        let mut audios: Vec<AudioTrack> = dash
            .items("audio")
            .iter()
            .map(|track| (track, Sound::Standard))
            .chain(
                dash.path(&["dolby", "audio"])
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default()
                    .iter()
                    .map(|track| (track, Sound::Dolby)),
            )
            .chain(
                dash.path(&["flac", "audio"])
                    .as_object()
                    .map(|_| (dash.path(&["flac", "audio"]), Sound::Lossless)),
            )
            .map(|(track, sound)| AudioTrack {
                id: track.number("id") as u32,
                sound,
                source: Source::from_json(track),
                bandwidth: track.number("bandwidth"),
            })
            .filter(|track| track.source.best().is_some())
            .collect();
        audios.sort_by_key(|track| std::cmp::Reverse(track.bandwidth));
        let progressive = value
            .items("durl")
            .first()
            .map(Source::from_json)
            .filter(|source| source.best().is_some());
        if videos.is_empty() && progressive.is_none() {
            return Err(crate::Error::Unreadable("no playable stream".to_owned()));
        }
        let mut available: Vec<u32> = videos.iter().map(|track| track.qn).collect();
        if videos.is_empty() {
            available.push(value.number("quality") as u32);
        }
        let qualities = value
            .items("support_formats")
            .iter()
            .map(|format| {
                let qn = format.number("quality") as u32;
                let locked = match (
                    available.contains(&qn),
                    format.flag("need_vip"),
                    format.flag("need_login"),
                ) {
                    (true, _, _) => None,
                    (false, true, _) => Some(Locked::Premium),
                    (false, false, true) => Some(Locked::SignIn),
                    (false, false, false) => Some(Locked::Premium),
                };
                Quality { qn, locked }
            })
            .collect();
        let resume = value.signed("last_play_time");
        Ok(PlayInfo {
            cid,
            qualities,
            videos,
            audios,
            progressive,
            duration: Duration::from_millis(value.number("timelength")),
            resume: (resume > 0 && value.number("last_play_cid") == cid.get())
                .then(|| Duration::from_millis(resume as u64)),
        })
    }

    #[must_use]
    pub fn tiers(&self) -> Vec<u32> {
        let mut tiers: Vec<u32> = self.videos.iter().map(|track| track.qn).collect();
        tiers.sort_unstable_by(|a, b| b.cmp(a));
        tiers.dedup();
        tiers
    }

    #[must_use]
    pub fn pick(&self, ceiling: Option<u32>, codecs: &[Codec], sound: Sound) -> Option<Pick<'_>> {
        let tier = self
            .tiers()
            .into_iter()
            .find(|tier| ceiling.is_none_or(|ceiling| *tier <= ceiling))
            .or_else(|| self.tiers().last().copied())?;
        let rank = |codec: Codec| {
            codecs
                .iter()
                .position(|known| *known == codec)
                .unwrap_or(codecs.len())
        };
        let video = self
            .videos
            .iter()
            .filter(|track| track.qn == tier)
            .min_by_key(|track| (rank(track.codec), std::cmp::Reverse(track.bandwidth)))?;
        let audio = self
            .audios
            .iter()
            .find(|track| track.sound == sound)
            .or_else(|| {
                self.audios
                    .iter()
                    .find(|track| track.sound == Sound::Standard)
            })
            .or(self.audios.first());
        Some(Pick { video, audio })
    }

    #[must_use]
    pub fn is_stale(&self) -> bool {
        self.videos
            .first()
            .map(|track| &track.source)
            .or(self.progressive.as_ref())
            .is_some_and(Source::is_stale)
    }
}
