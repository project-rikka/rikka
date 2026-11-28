use files_convert::{Codec, Compression, Quality, Scale};
use rikka_settings::seam::Preferences;
use rikka_settings::{Key, Schema};
use rikka_types::Choice;

const DOMAIN: &str = "rikka.files";
const AUTOMOUNT: &str = "automount";
const COMPRESS_CODEC: &str = "compress-codec";
const COMPRESS_QUALITY: &str = "compress-quality";
const COMPRESS_SIZE: &str = "compress-size";
const COMPRESS_SOUND: &str = "compress-sound";
const ORIGINAL_SIZE: i64 = 0;

#[derive(Debug)]
pub struct Config(Preferences);

impl Config {
    #[must_use]
    pub fn load() -> Self {
        Self(Preferences::open(Self::schema()))
    }

    #[must_use]
    pub fn schema() -> Schema {
        let chosen = Compression::default();
        Schema::new(DOMAIN)
            .summary("Files")
            .key(Key::bool(AUTOMOUNT, true).summary("Mount disks automatically when plugged in"))
            .key(Key::choice::<Codec>(COMPRESS_CODEC).summary("Video codec for compressed videos"))
            .key(
                Key::string(COMPRESS_QUALITY, chosen.quality.slug())
                    .choices(Quality::ALL.iter().map(|quality| quality.slug()))
                    .summary("Picture and sound quality for compressed videos"),
            )
            .key(
                Key::int(COMPRESS_SIZE, size_of(chosen.scale))
                    .choices(Compression::SIZES.map(size_of))
                    .summary("Short side of compressed videos in pixels, 0 keeps the original"),
            )
            .key(Key::bool(COMPRESS_SOUND, chosen.sound).summary("Keep sound in compressed videos"))
    }

    pub fn automount(&mut self) -> bool {
        self.0.refresh();
        self.0.get(AUTOMOUNT)
    }

    pub fn compression(&mut self) -> Compression {
        self.0.refresh();
        let size: i64 = self.0.get(COMPRESS_SIZE);
        Compression {
            codec: self.0.choice(COMPRESS_CODEC),
            quality: self.0.choice(COMPRESS_QUALITY),
            scale: Compression::SIZES
                .into_iter()
                .find(|scale| size_of(*scale) == size)
                .unwrap_or_default(),
            sound: self.0.get(COMPRESS_SOUND),
        }
    }

    pub fn set_compression(&mut self, compression: Compression) {
        self.0.set_choice(COMPRESS_CODEC, compression.codec);
        self.0.set_choice(COMPRESS_QUALITY, compression.quality);
        let size = size_of(compression.scale);
        if self.0.get::<i64>(COMPRESS_SIZE) != size {
            self.0.set(COMPRESS_SIZE, size);
        }
        if self.0.get::<bool>(COMPRESS_SOUND) != compression.sound {
            self.0.set(COMPRESS_SOUND, compression.sound);
        }
    }
}

fn size_of(scale: Scale) -> i64 {
    match scale {
        Scale::ShortSide(side) | Scale::LongestSide(side) => i64::from(side),
        Scale::Original | Scale::Half => ORIGINAL_SIZE,
    }
}
