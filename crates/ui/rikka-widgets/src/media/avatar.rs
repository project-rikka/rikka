use rikka_types::Color;
use rikka_ui::text::{Label, TextStyled, text};
use rikka_ui::{Element, ImageSource, Length, Style, Styled, View, palette};

use crate::blocks::container::container;
use crate::blocks::flex::column_of;
use crate::blocks::spacer::spacer;
use crate::media::fit::ImageFit;
use crate::media::image::image;

const EXTENT: f32 = 32.0;
const TONE: f32 = 0.18;
const INITIALS: f32 = 0.4;
const SMALLEST_INITIALS: f32 = 9.0;
const STATUS: f32 = 0.36;
const SMALLEST_STATUS: f32 = 8.0;
const STATUS_RING: f32 = 2.0;

#[must_use]
pub struct Avatar {
    name: Label,
    picture: Option<ImageSource>,
    extent: f32,
    radius: Option<f32>,
    tint: Option<Color>,
    status: Option<Color>,
    ring: Option<Color>,
    style: Style,
}

pub fn avatar(name: impl Into<Label>) -> Avatar {
    Avatar {
        name: name.into(),
        picture: None,
        extent: EXTENT,
        radius: None,
        tint: None,
        status: None,
        ring: None,
        style: Style::default(),
    }
}

impl Avatar {
    pub fn picture(mut self, picture: impl Into<Option<ImageSource>>) -> Self {
        self.picture = picture.into();
        self
    }

    pub fn extent(mut self, extent: f32) -> Self {
        self.extent = extent;
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = Some(radius);
        self
    }

    pub fn tint(mut self, tint: Color) -> Self {
        self.tint = Some(tint);
        self
    }

    pub fn status(mut self, status: impl Into<Option<Color>>) -> Self {
        self.status = status.into();
        self
    }

    pub fn ring(mut self, ring: Color) -> Self {
        self.ring = Some(ring);
        self
    }

    fn face(&self) -> Element {
        let side = Length::px(self.extent);
        let radius = self.radius.unwrap_or(self.extent / 2.0);
        let tint = self.tint.unwrap_or_else(|| palette().accent);
        let initials = container(
            text(initials(self.name.as_str()))
                .text_size(Length::px((self.extent * INITIALS).max(SMALLEST_INITIALS)))
                .semibold()
                .color(tint)
                .no_wrap(),
        )
        .center()
        .background(tint.with_alpha(TONE))
        .radius(radius)
        .size(side, side)
        .build();
        let Some(picture) = self.picture.clone() else {
            return initials;
        };
        let picture = image(picture)
            .fit(ImageFit::Cover)
            .radius(radius)
            .size(side, side)
            .position(0.0, 0.0)
            .build();
        container(column_of([initials, picture]))
            .size(side, side)
            .build()
    }

    fn status_dot(&self, status: Color) -> Element {
        let dot = (self.extent * STATUS).round().max(SMALLEST_STATUS);
        let at = self.extent - dot + STATUS_RING;
        container(spacer())
            .background(status)
            .border(STATUS_RING, self.ring.unwrap_or_else(|| palette().surface))
            .radius(dot / 2.0)
            .size(Length::px(dot), Length::px(dot))
            .position(at, at)
            .build()
    }
}

impl View for Avatar {
    fn build(self) -> Element {
        let side = Length::px(self.extent);
        let mut layers = vec![self.face()];
        if let Some(status) = self.status {
            layers.push(self.status_dot(status));
        }
        container(column_of(layers))
            .size(side, side)
            .styled(self.style)
            .build()
    }
}

impl std::fmt::Debug for Avatar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Avatar")
            .field("name", &self.name)
            .field("extent", &self.extent)
            .finish_non_exhaustive()
    }
}

impl Styled for Avatar {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

fn initials(name: &str) -> String {
    let mut words = name
        .split_whitespace()
        .filter_map(|word| word.chars().next());
    let Some(first) = words.next() else {
        return String::new();
    };
    let mut initials: String = first.to_uppercase().collect();
    let cased = first.is_lowercase() || first.is_uppercase();
    if cased && let Some(last) = words.next_back() {
        initials.extend(last.to_uppercase());
    }
    initials
}
