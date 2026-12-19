#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Avatar {
    url: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PictureSize {
    Thumb,
    Small,
    Medium,
    Large,
    Original,
}

const AVATAR_SUFFIXES: [&str; 4] = ["_normal", "_bigger", "_mini", "_200x200"];

impl Avatar {
    #[must_use]
    pub fn new(url: impl Into<String>) -> Avatar {
        Avatar { url: url.into() }
    }

    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    #[must_use]
    pub fn url_for(&self, pixels: u32) -> String {
        let suffix = match pixels {
            0..=48 => "_normal",
            49..=73 => "_bigger",
            74..=200 => "_200x200",
            201..=400 => "_400x400",
            _ => "",
        };
        let Some(dot) = self
            .url
            .rfind('.')
            .filter(|dot| *dot > self.url.rfind('/').unwrap_or(0))
        else {
            return self.url.clone();
        };
        let (stem, extension) = self.url.split_at(dot);
        let stem = AVATAR_SUFFIXES
            .iter()
            .chain(std::iter::once(&"_400x400"))
            .find_map(|known| stem.strip_suffix(known))
            .unwrap_or(stem);
        format!("{stem}{suffix}{extension}")
    }
}

impl PictureSize {
    #[must_use]
    pub fn for_pixels(pixels: u32) -> PictureSize {
        match pixels {
            0..=150 => PictureSize::Thumb,
            151..=680 => PictureSize::Small,
            681..=1200 => PictureSize::Medium,
            1201..=2048 => PictureSize::Large,
            _ => PictureSize::Original,
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            PictureSize::Thumb => "thumb",
            PictureSize::Small => "small",
            PictureSize::Medium => "medium",
            PictureSize::Large => "large",
            PictureSize::Original => "orig",
        }
    }
}

#[must_use]
pub fn sized_picture(url: &str, size: PictureSize) -> String {
    let (base, _) = url.split_once('?').unwrap_or((url, ""));
    let Some(dot) = base
        .rfind('.')
        .filter(|dot| *dot > base.rfind('/').unwrap_or(0))
    else {
        return format!("{base}?name={}", size.name());
    };
    let (stem, extension) = base.split_at(dot);
    let format = match &extension[1..] {
        "jpeg" => "jpg",
        other => other,
    };
    format!("{stem}?format={format}&name={}", size.name())
}
