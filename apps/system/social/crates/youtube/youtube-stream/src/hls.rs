#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Codec {
    Avc,
    Hevc,
    Vp9,
    Av1,
    Other,
}

impl Codec {
    fn from_codecs(codecs: &str) -> Codec {
        let video = codecs.split(',').next().unwrap_or_default().trim();
        if video.starts_with("avc1") || video.starts_with("avc3") {
            Codec::Avc
        } else if video.starts_with("hvc1") || video.starts_with("hev1") {
            Codec::Hevc
        } else if video.starts_with("vp09") || video.starts_with("vp9") {
            Codec::Vp9
        } else if video.starts_with("av01") {
            Codec::Av1
        } else {
            Codec::Other
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Variant {
    pub url: String,
    pub width: u32,
    pub height: u32,
    pub frame_rate: f32,
    pub bandwidth: u64,
    pub codec: Codec,
    pub high_dynamic_range: bool,
    pub audio: Option<String>,
}

impl Variant {
    #[must_use]
    pub fn tier(&self) -> u32 {
        self.width.min(self.height)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rendition {
    pub url: String,
    pub group: String,
    pub name: String,
    pub language: Option<String>,
    pub default: bool,
    pub original: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaptionTrack {
    pub url: String,
    pub name: String,
    pub language: String,
    pub automatic: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Master {
    pub variants: Vec<Variant>,
    pub audio: Vec<Rendition>,
    pub captions: Vec<CaptionTrack>,
    pub loudness: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pick<'a> {
    pub picture: &'a Variant,
    pub sound: Option<&'a Rendition>,
}

impl Master {
    #[must_use]
    pub fn tiers(&self) -> Vec<u32> {
        let mut tiers: Vec<u32> = self.variants.iter().map(Variant::tier).collect();
        tiers.sort_unstable_by(|a, b| b.cmp(a));
        tiers.dedup();
        tiers
    }

    #[must_use]
    pub fn pick(&self, ceiling: Option<u32>, voice: Option<&str>) -> Option<Pick<'_>> {
        let ceiling = ceiling.unwrap_or(u32::MAX);
        let picture = self
            .variants
            .iter()
            .filter(|variant| variant.tier() <= ceiling)
            .max_by(|a, b| {
                (a.tier(), !a.high_dynamic_range, std::cmp::Reverse(a.codec))
                    .cmp(&(b.tier(), !b.high_dynamic_range, std::cmp::Reverse(b.codec)))
                    .then(a.frame_rate.total_cmp(&b.frame_rate))
                    .then(a.bandwidth.cmp(&b.bandwidth))
            })
            .or_else(|| self.variants.iter().min_by_key(|variant| variant.tier()))?;
        let group: Vec<&Rendition> = self
            .audio
            .iter()
            .filter(|rendition| Some(&rendition.group) == picture.audio.as_ref())
            .collect();
        let chosen = voice.and_then(|voice| {
            group.iter().copied().find(|rendition| {
                rendition.name == voice
                    || rendition.language.as_deref().is_some_and(|language| {
                        language == voice || language.starts_with(&format!("{voice}-"))
                    })
            })
        });
        let sound = chosen
            .or_else(|| group.iter().copied().find(|rendition| rendition.original))
            .or_else(|| group.iter().copied().find(|rendition| rendition.default))
            .or_else(|| group.first().copied());
        Some(Pick { picture, sound })
    }

    #[must_use]
    pub fn voices(&self) -> Vec<&Rendition> {
        let mut seen: Vec<&Rendition> = Vec::new();
        for rendition in &self.audio {
            if !seen.iter().any(|known| known.name == rendition.name) {
                seen.push(rendition);
            }
        }
        match seen.len() > 1 {
            true => seen,
            false => Vec::new(),
        }
    }

    #[must_use]
    pub fn parse(playlist: &str) -> Master {
        let mut master = Master::default();
        let mut lines = playlist.lines().map(str::trim);
        while let Some(line) = lines.next() {
            if let Some(attributes) = line.strip_prefix("#EXT-X-MEDIA:") {
                master.media(&Attributes::parse(attributes));
            } else if let Some(attributes) = line.strip_prefix("#EXT-X-STREAM-INF:") {
                let attributes = Attributes::parse(attributes);
                let Some(url) = lines
                    .by_ref()
                    .find(|line| !line.is_empty() && !line.starts_with('#'))
                else {
                    break;
                };
                if master.loudness.is_none() {
                    master.loudness = attributes
                        .get("YT-EXT-ABSOLUTE-LOUDNESS")
                        .and_then(|loudness| loudness.parse().ok());
                }
                master.variant(&attributes, url);
            }
        }
        master
    }

    fn media(&mut self, attributes: &Attributes<'_>) {
        let Some(url) = attributes.get("URI") else {
            return;
        };
        let name = attributes.get("NAME").unwrap_or_default().to_owned();
        let language = attributes.get("LANGUAGE").map(str::to_owned);
        match attributes.get("TYPE") {
            Some("AUDIO") => self.audio.push(Rendition {
                url: url.to_owned(),
                group: attributes.get("GROUP-ID").unwrap_or_default().to_owned(),
                default: attributes.get("DEFAULT") == Some("YES"),
                original: url.contains("acont%3Doriginal")
                    || url.contains("acont=original")
                    || url.contains("acont/original"),
                name,
                language,
            }),
            Some("SUBTITLES") => self.captions.push(CaptionTrack {
                automatic: url.contains("caps=asr")
                    || url.contains("caps%3Dasr")
                    || url.contains("kind=asr")
                    || url.contains("kind%3Dasr"),
                url: url.to_owned(),
                language: language.unwrap_or_default(),
                name,
            }),
            _ => {}
        }
    }

    fn variant(&mut self, attributes: &Attributes<'_>, url: &str) {
        let (width, height) = attributes
            .get("RESOLUTION")
            .and_then(|resolution| resolution.split_once('x'))
            .and_then(|(width, height)| Some((width.parse().ok()?, height.parse().ok()?)))
            .unwrap_or((0, 0));
        let codecs = attributes.get("CODECS").unwrap_or_default();
        self.variants.push(Variant {
            url: url.to_owned(),
            width,
            height,
            frame_rate: attributes
                .get("FRAME-RATE")
                .and_then(|rate| rate.parse().ok())
                .unwrap_or(0.0),
            bandwidth: attributes
                .get("BANDWIDTH")
                .and_then(|bandwidth| bandwidth.parse().ok())
                .unwrap_or(0),
            codec: Codec::from_codecs(codecs),
            high_dynamic_range: attributes
                .get("VIDEO-RANGE")
                .is_some_and(|range| range != "SDR"),
            audio: attributes.get("AUDIO").map(str::to_owned),
        });
    }
}

struct Attributes<'a> {
    pairs: Vec<(&'a str, &'a str)>,
}

impl<'a> Attributes<'a> {
    fn parse(text: &'a str) -> Attributes<'a> {
        let mut pairs = Vec::new();
        let mut rest = text;
        while !rest.is_empty() {
            let Some((key, after)) = rest.split_once('=') else {
                break;
            };
            let (value, remainder) = match after.strip_prefix('"') {
                Some(quoted) => match quoted.split_once('"') {
                    Some((value, remainder)) => (value, remainder),
                    None => (quoted, ""),
                },
                None => match after.split_once(',') {
                    Some((value, remainder)) => (value, remainder),
                    None => (after, ""),
                },
            };
            pairs.push((key.trim(), value));
            rest = remainder.trim_start_matches(',');
        }
        Attributes { pairs }
    }

    fn get(&self, key: &str) -> Option<&'a str> {
        self.pairs
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| *value)
    }
}

pub(crate) fn segments(playlist: &str) -> Vec<&str> {
    playlist
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}
