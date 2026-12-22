use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use serde_json::Value as Json;
use video_editor_project::{Edge, Marks, Project, Rate, Timecode};

use crate::order::ClipRef;

pub(crate) use rikka_assist_steps::Parsed;

#[derive(Clone, Debug, PartialEq)]
pub enum Time {
    Frame(i64),
    Seconds(f64),
    Timecode(String),
    Start,
    End,
    Playhead,
    In,
    Out,
    Clip(ClipRef, Edge),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Length {
    Frames(i64),
    Seconds(f64),
    Timecode(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Clock {
    pub rate: Rate,
    pub end: i64,
    pub playhead: Option<i64>,
    pub marks: Marks,
    pub(crate) clips: Arc<HashMap<ClipRef, Range<i64>>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub from: Time,
    pub to: Time,
}

impl Clock {
    #[must_use]
    pub fn of_project(project: &Project, playhead: i64) -> Clock {
        Clock {
            rate: project.rate(),
            end: project.end(),
            playhead: Some(playhead),
            marks: project.marks(),
            clips: Arc::new(
                project
                    .clips()
                    .map(|(_, clip)| (ClipRef::Id(clip.id().number()), clip.span()))
                    .collect(),
            ),
        }
    }

    #[must_use]
    pub fn of_media(rate: Rate, frames: i64) -> Clock {
        Clock {
            rate,
            end: frames,
            playhead: None,
            marks: Marks::default(),
            clips: Arc::default(),
        }
    }

    #[must_use]
    pub fn timecode(&self, frame: i64) -> String {
        Timecode::from_frame(frame, self.rate).to_string()
    }

    #[must_use]
    pub fn stamp(&self, frame: i64) -> String {
        format!("{} (frame {frame})", self.timecode(frame))
    }

    #[must_use]
    pub fn seconds(&self, frames: i64) -> f64 {
        frames as f64 / self.rate.per_second()
    }
}

impl Time {
    pub fn parse(value: &Json) -> Parsed<Time> {
        match value {
            Json::Number(number) => match number.as_i64() {
                Some(frame) => Ok(Time::Frame(frame)),
                None => Err(format!(
                    "{number} is no frame number; give whole frames, \"12.5s\" or a timecode"
                )),
            },
            Json::String(text) => Time::read(text.trim()),
            other => Err(format!(
                "{other} is no time; give a frame number, \"12.5s\", \"HH:MM:SS:FF\", \"start\", \"end\", \"playhead\", \"in\", \"out\" or a clip's \"c12.start\" or \"c12.end\""
            )),
        }
    }

    fn read(text: &str) -> Parsed<Time> {
        Ok(match text {
            "start" => Time::Start,
            "end" => Time::End,
            "playhead" => Time::Playhead,
            "in" => Time::In,
            "out" => Time::Out,
            _ => match (text.strip_suffix(".start"), text.strip_suffix(".end")) {
                (Some(clip), _) => Time::Clip(ClipRef::read(clip)?, Edge::Head),
                (_, Some(clip)) => Time::Clip(ClipRef::read(clip)?, Edge::Tail),
                (None, None) => match Length::read(text)? {
                    Length::Frames(frame) => Time::Frame(frame),
                    Length::Seconds(seconds) => Time::Seconds(seconds),
                    Length::Timecode(timecode) => Time::Timecode(timecode),
                },
            },
        })
    }

    pub fn frame(&self, clock: &Clock) -> Parsed<i64> {
        let frame = match self {
            Time::Frame(frame) => *frame,
            Time::Seconds(seconds) => (seconds * clock.rate.per_second()).round() as i64,
            Time::Timecode(text) => Timecode::parse(text, clock.rate)
                .ok_or_else(|| format!("\"{text}\" is no timecode at this frame rate"))?,
            Time::Start => 0,
            Time::End => clock.end,
            Time::Playhead => clock
                .playhead
                .ok_or_else(|| "a source has no playhead".to_owned())?,
            Time::In => clock
                .marks
                .mark_in
                .ok_or_else(|| "no In point is marked".to_owned())?,
            Time::Out => clock
                .marks
                .mark_out
                .map(|out| out + 1)
                .ok_or_else(|| "no Out point is marked".to_owned())?,
            Time::Clip(clip, edge) => {
                let span = clock
                    .clips
                    .get(clip)
                    .ok_or_else(|| format!("there is no clip {clip} to time by"))?;
                match edge {
                    Edge::Head => span.start,
                    Edge::Tail => span.end,
                }
            }
        };
        match frame >= 0 {
            true => Ok(frame),
            false => Err(format!("{frame} lies before the start")),
        }
    }
}

impl Length {
    pub fn parse(value: &Json) -> Parsed<Length> {
        match value {
            Json::Number(number) => match number.as_i64() {
                Some(frames) => Ok(Length::Frames(frames)),
                None => Err(format!(
                    "{number} is no whole number of frames; give frames, \"0.5s\" or a timecode"
                )),
            },
            Json::String(text) => Length::read(text.trim()),
            other => Err(format!(
                "{other} is no length; give frames, \"0.5s\" or \"HH:MM:SS:FF\""
            )),
        }
    }

    fn read(text: &str) -> Parsed<Length> {
        if let Some(seconds) = text.strip_suffix('s') {
            return seconds
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|seconds| seconds.is_finite())
                .map(Length::Seconds)
                .ok_or_else(|| format!("\"{text}\" is no number of seconds"));
        }
        if let Ok(frames) = text.parse::<i64>() {
            return Ok(Length::Frames(frames));
        }
        let digits = text.trim_start_matches('-');
        match !digits.is_empty()
            && digits
                .chars()
                .all(|character| character.is_ascii_digit() || matches!(character, ':' | ';' | '.'))
        {
            true => Ok(Length::Timecode(text.to_owned())),
            false => Err(format!(
                "\"{text}\" is no time; give frames, \"12.5s\", \"HH:MM:SS:FF\", \"start\", \"end\", \"playhead\", \"in\", \"out\" or a clip's \"c12.start\" or \"c12.end\""
            )),
        }
    }

    pub fn frames(&self, rate: Rate) -> Parsed<i64> {
        match self {
            Length::Frames(frames) => Ok(*frames),
            Length::Seconds(seconds) => Ok((seconds * rate.per_second()).round() as i64),
            Length::Timecode(text) => Timecode::parse(text, rate)
                .ok_or_else(|| format!("\"{text}\" is no timecode at this frame rate")),
        }
    }

    pub fn positive(&self, rate: Rate) -> Parsed<i64> {
        let frames = self.frames(rate)?;
        match frames > 0 {
            true => Ok(frames),
            false => Err(format!("a length of {frames} frames is too short")),
        }
    }
}

impl Span {
    pub fn frames(&self, clock: &Clock) -> Parsed<std::ops::Range<i64>> {
        let (from, to) = (self.from.frame(clock)?, self.to.frame(clock)?);
        match to > from {
            true => Ok(from..to),
            false => Err(format!(
                "the span from {} to {} is empty",
                clock.timecode(from),
                clock.timecode(to)
            )),
        }
    }
}
