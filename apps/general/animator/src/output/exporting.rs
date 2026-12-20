use animator_cast::Resolution;
use animator_export::{BITRATES, Encoding, Export, Projection, Target};
use animator_panorama::Panorama;
use rikka_app::prelude::*;
use rikka_model::mmd::FRAMES_PER_SECOND;
use rikka_video::{Container, RateMode};

use super::sizing::Sizing;

const LAST_FRAME: u32 = FRAMES_PER_SECOND as u32 * 60 * 60 * 4;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Contents {
    pub(crate) figures: bool,
    pub(crate) sound: bool,
}

#[derive(Debug)]
pub(crate) struct Exporting {
    sizing: Sizing,
    encoding: Encoding,
    projection: Projection,
    first: TextDocument,
    last: TextDocument,
    bitrate: TextDocument,
    contents: Contents,
    asking: bool,
}

impl Exporting {
    pub(super) fn new(
        resolution: Resolution,
        encoding: Encoding,
        projection: Projection,
        last_frame: u32,
        contents: Contents,
        key: u64,
    ) -> Self {
        let mut exporting = Self {
            sizing: Sizing::new(resolution, key),
            encoding,
            projection,
            first: TextDocument::new("0"),
            last: TextDocument::new(last_frame.to_string()),
            bitrate: TextDocument::new(encoding.bitrate.to_string()),
            contents,
            asking: false,
        };
        exporting.fit_container();
        exporting
    }

    pub(crate) fn key(&self) -> u64 {
        self.sizing.key()
    }

    pub(crate) fn sizing(&self) -> &Sizing {
        &self.sizing
    }

    pub(super) fn sizing_mut(&mut self) -> &mut Sizing {
        &mut self.sizing
    }

    pub(crate) fn encoding(&self) -> &Encoding {
        &self.encoding
    }

    pub(crate) fn encoding_mut(&mut self) -> &mut Encoding {
        &mut self.encoding
    }

    pub(crate) fn projection(&self) -> Projection {
        self.projection
    }

    pub(crate) fn projection_mut(&mut self) -> &mut Projection {
        &mut self.projection
    }

    pub(crate) fn choose_projection(&mut self, panorama: Option<Panorama>) {
        self.projection = self.projection.choose(panorama);
        self.fit_container();
    }

    fn fit_container(&mut self) {
        if self.projection.panorama.is_some() && !self.encoding.container.holds_spherical() {
            self.encoding.container = Container::Mp4;
        }
    }

    pub(crate) fn first(&self) -> &TextDocument {
        &self.first
    }

    pub(crate) fn last(&self) -> &TextDocument {
        &self.last
    }

    pub(crate) fn bitrate(&self) -> &TextDocument {
        &self.bitrate
    }

    pub(crate) fn has_sound(&self) -> bool {
        self.contents.sound
    }

    pub(crate) fn can_export(&self) -> bool {
        let filled = match self.encoding.target {
            Target::Video => self.contents.figures,
            Target::Audio => self.contents.sound,
        };
        filled && self.export().is_some() && !self.asking
    }

    pub(crate) fn is_asking(&self) -> bool {
        self.asking
    }

    pub(crate) fn ask(&mut self, asking: bool) {
        self.asking = asking;
    }

    pub(crate) fn resolution(&self) -> Option<Resolution> {
        match self.projection.panorama {
            Some(_) => self.projection.resolution(),
            None => self.sizing.drafted().filter(|drafted| drafted.is_even()),
        }
    }

    pub(crate) fn range(&self) -> Option<(u32, u32)> {
        let first = frame(&self.first.text())?;
        let last = frame(&self.last.text())?;
        (first <= last).then_some((first, last))
    }

    pub(crate) fn typed_bitrate(&self) -> Option<u32> {
        self.bitrate
            .text()
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|bitrate| BITRATES.contains(bitrate))
    }

    pub(crate) fn export(&self) -> Option<Export> {
        let resolution = self.resolution()?;
        let (first, last) = self.range()?;
        let mut encoding = self.encoding;
        match encoding.rate {
            RateMode::Bitrate => encoding.bitrate = self.typed_bitrate()?,
            RateMode::Quality => {
                if let Some(bitrate) = self.typed_bitrate() {
                    encoding.bitrate = bitrate;
                }
            }
        }
        Some(Export {
            resolution,
            encoding,
            first,
            last,
            sphere: self.projection.sphere(),
        })
    }
}

pub(crate) fn frame(typed: &str) -> Option<u32> {
    typed
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|frame| *frame <= LAST_FRAME)
}
