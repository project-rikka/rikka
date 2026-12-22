use std::path::Path;

use video_editor_project::{Art, Project};

use crate::order::Caption;
use crate::time::{Parsed, Time};

const LARGEST: u64 = 8 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubtitleFormat {
    SubRip,
    WebVtt,
}

impl SubtitleFormat {
    pub fn for_path(path: &Path) -> Parsed<SubtitleFormat> {
        match path
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("srt") => Ok(SubtitleFormat::SubRip),
            Some("vtt") => Ok(SubtitleFormat::WebVtt),
            _ => Err(format!("{} is no .srt or .vtt file", path.display())),
        }
    }

    fn separator(self) -> char {
        match self {
            SubtitleFormat::SubRip => ',',
            SubtitleFormat::WebVtt => '.',
        }
    }
}

pub(crate) fn read(path: &Path) -> Parsed<Vec<Caption>> {
    SubtitleFormat::for_path(path)?;
    let bytes = rikka_fs::read_at_most(path, LARGEST)
        .map_err(|error| format!("{} cannot be read: {error}", path.display()))?;
    captions(&String::from_utf8_lossy(&bytes))
}

pub fn captions(text: &str) -> Parsed<Vec<Caption>> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let captions: Vec<Caption> = text.split("\n\n").filter_map(cue).collect();
    match captions.is_empty() {
        true => Err("the file holds no timed captions".to_owned()),
        false => Ok(captions),
    }
}

fn cue(block: &str) -> Option<Caption> {
    let mut lines = block.lines().skip_while(|line| !line.contains("-->"));
    let (from, to) = lines.next()?.split_once("-->")?;
    let from = seconds(from.trim())?;
    let to = seconds(to.split_whitespace().next()?)?;
    let text = lines.map(plain).collect::<Vec<String>>().join("\n");
    (!text.trim().is_empty()).then(|| Caption {
        text: text.trim().to_owned(),
        from: Time::Seconds(from),
        to: Time::Seconds(to),
    })
}

fn seconds(stamp: &str) -> Option<f64> {
    stamp
        .replace(',', ".")
        .split(':')
        .try_fold(0.0, |whole, part| {
            let part: f64 = part.parse().ok()?;
            Some(whole * 60.0 + part)
        })
}

fn plain(line: &str) -> String {
    let mut text = String::with_capacity(line.len());
    let mut tagged = false;
    for letter in line.chars() {
        match (letter, tagged) {
            ('<', _) => tagged = true,
            ('>', true) => tagged = false,
            (letter, false) => text.push(letter),
            (_, true) => {}
        }
    }
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// The text items of `layer`, or of the layer that holds the most of them, as a
/// subtitle file.
pub fn subtitles(
    project: &Project,
    layer: Option<usize>,
    format: SubtitleFormat,
) -> Parsed<String> {
    let texts: Vec<(usize, f64, f64, String)> = project
        .clips()
        .filter_map(|(layer, clip)| match clip.art_at(clip.start())? {
            Art::Text { lettering, .. } => {
                let rate = project.rate().per_second();
                Some((
                    layer,
                    clip.start() as f64 / rate,
                    clip.end() as f64 / rate,
                    lettering.text,
                ))
            }
            _ => None,
        })
        .collect();
    let layer = match layer {
        Some(layer) => layer,
        None => {
            let count = |layer: usize| texts.iter().filter(|text| text.0 == layer).count();
            texts
                .iter()
                .map(|text| text.0)
                .max_by_key(|layer| count(*layer))
                .ok_or("the timeline holds no text")?
        }
    };
    let mut cues: Vec<_> = texts.into_iter().filter(|text| text.0 == layer).collect();
    if cues.is_empty() {
        return Err(format!("layer {layer} holds no text"));
    }
    cues.sort_by(|left, right| left.1.total_cmp(&right.1));
    let mut file = match format {
        SubtitleFormat::SubRip => String::new(),
        SubtitleFormat::WebVtt => "WEBVTT\n\n".to_owned(),
    };
    for (index, (_, from, to, text)) in cues.iter().enumerate() {
        file.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            index + 1,
            stamp(*from, format),
            stamp(*to, format),
            text.trim()
        ));
    }
    Ok(file)
}

fn stamp(seconds: f64, format: SubtitleFormat) -> String {
    let thousandths = (seconds * 1000.0).round() as u64;
    format!(
        "{:02}:{:02}:{:02}{}{:03}",
        thousandths / 3_600_000,
        thousandths / 60_000 % 60,
        thousandths / 1000 % 60,
        format.separator(),
        thousandths % 1000
    )
}
