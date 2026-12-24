use std::time::Duration;

use rikka_innertube::{Innertube, answered};

use crate::error::Result;
use crate::hls::{CaptionTrack, segments};

const TRANSITION: Duration = Duration::from_millis(50);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cue {
    pub start: Duration,
    pub end: Duration,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Captions {
    cues: Vec<Cue>,
}

impl Captions {
    #[must_use]
    pub fn parse(document: &str) -> Captions {
        let mut captions = Captions::default();
        captions.extend(document);
        captions
    }

    #[must_use]
    pub fn cues(&self) -> &[Cue] {
        &self.cues
    }

    #[must_use]
    pub fn at(&self, time: Duration) -> Option<String> {
        let shown: Vec<&str> = self
            .cues
            .iter()
            .filter(|cue| cue.start <= time && time < cue.end)
            .map(|cue| cue.text.as_str())
            .collect();
        (!shown.is_empty()).then(|| shown.join("\n"))
    }

    fn extend(&mut self, document: &str) {
        let blocks = document
            .split("\n\n")
            .map(str::trim)
            .filter(|block| !block.is_empty());
        for block in blocks {
            let mut lines = block.lines();
            let Some(timing) = lines.by_ref().find(|line| line.contains("-->")) else {
                continue;
            };
            let Some((start, end)) = timing.split_once("-->") else {
                continue;
            };
            let end = end.split_whitespace().next().unwrap_or_default();
            let (Some(start), Some(end)) = (stamp(start.trim()), stamp(end)) else {
                continue;
            };
            if end <= start || end - start < TRANSITION {
                continue;
            }
            let previous = self.cues.last().map(|cue| cue.text.clone());
            let text: Vec<String> = lines
                .map(plain)
                .map(|line| line.trim().to_owned())
                .filter(|line| !line.is_empty())
                .filter(|line| {
                    previous
                        .as_deref()
                        .is_none_or(|previous| !previous.lines().any(|shown| shown == line))
                })
                .collect();
            if text.is_empty() {
                continue;
            }
            self.cues.push(Cue {
                start,
                end,
                text: text.join("\n"),
            });
        }
    }
}

pub async fn captions(tube: &Innertube, track: &CaptionTrack) -> Result<Captions> {
    let playlist = text(tube, &track.url).await?;
    let mut captions = Captions::default();
    match playlist.trim_start().starts_with("WEBVTT") {
        true => captions.extend(&playlist),
        false => {
            for segment in segments(&playlist) {
                captions.extend(&text(tube, segment).await?);
            }
        }
    }
    Ok(captions)
}

async fn text(tube: &Innertube, url: &str) -> Result<String> {
    Ok(answered(tube.http().get(url), "captions")
        .await?
        .text()
        .await
        .map_err(rikka_innertube::Error::unreachable)?
        .replace("\r\n", "\n"))
}

fn stamp(text: &str) -> Option<Duration> {
    let (clock, fraction) = text.split_once('.').unwrap_or((text, "0"));
    let seconds = clock.split(':').try_fold(0u64, |total, part| {
        total.checked_mul(60)?.checked_add(part.parse().ok()?)
    })?;
    let millis: u64 = format!("{fraction:0<3}").get(..3)?.parse().ok()?;
    Duration::from_secs(seconds).checked_add(Duration::from_millis(millis))
}

fn plain(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut tag = false;
    for character in line.chars() {
        match character {
            '<' => tag = true,
            '>' if tag => tag = false,
            _ if !tag => out.push(character),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}
