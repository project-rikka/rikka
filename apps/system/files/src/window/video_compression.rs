use files_config::Config;
use files_convert::{Codec, Compress, Compression, Quality};
use rikka_app::prelude::*;

use crate::window::archives::local;
use crate::window::jobs::After;
use crate::window::{Dialog, VideoCompression, WindowState};

impl WindowState {
    pub(super) fn video_compressible(&self) -> bool {
        self.convertible_entries().is_some_and(|entries| {
            files_convert::compressible(
                entries
                    .iter()
                    .map(|entry| (entry.name.as_str(), &entry.mime)),
            )
        })
    }

    pub(super) fn show_video_compression(&mut self) {
        if !self.video_compressible() {
            return;
        }
        let compression = self.config().compression();
        self.dialog.show(Dialog::CompressVideo(VideoCompression {
            sources: self.tabs.active().selection(),
            compression,
        }));
    }

    pub(crate) fn compress_video_quality(&mut self, index: usize) {
        self.edit_compression(|compression| {
            compression.quality = Quality::ALL[index.min(Quality::ALL.len() - 1)];
        });
    }

    pub(crate) fn compress_video_codec(&mut self, index: usize) {
        self.edit_compression(|compression| {
            compression.codec = Codec::ALL[index.min(Codec::ALL.len() - 1)];
        });
    }

    pub(crate) fn compress_video_size(&mut self, index: usize) {
        self.edit_compression(|compression| {
            compression.scale = Compression::SIZES[index.min(Compression::SIZES.len() - 1)];
        });
    }

    pub(crate) fn compress_video_sound(&mut self, sound: bool) {
        self.edit_compression(|compression| compression.sound = sound);
    }

    pub(super) fn compress_video(&mut self) {
        let Some(Dialog::CompressVideo(sheet)) = self.dialog.showing() else {
            return;
        };
        let (sources, compression) = (sheet.sources.clone(), sheet.compression);
        self.dismiss();
        let Some(sources) = local(&sources) else {
            return;
        };
        self.config().set_compression(compression);
        let order = Compress {
            sources,
            compression,
            suffix: tr!("files.compress-video.suffix").to_string(),
            not_smaller: tr!("files.compress-video.not-smaller").to_string(),
        };
        self.jobs
            .run(files_convert::compress(order), After::Nothing);
    }

    fn edit_compression(&mut self, edit: impl FnOnce(&mut Compression)) {
        if let Some(Dialog::CompressVideo(sheet)) = self.dialog.showing_mut() {
            edit(&mut sheet.compression);
        }
    }

    fn config(&mut self) -> &mut Config {
        self.config.get_or_insert_with(Config::load)
    }
}
