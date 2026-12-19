use rikka_types::{Rect, Size as Extent};
use serde::{Deserialize, Serialize, Serializer};

use crate::area::{Area, GAP, Spot, tidy};
use crate::content::Content;
use crate::place::{Frame, Place};

const CELL: f32 = 152.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WidgetId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Clock,
    Calendar,
    Weather,
    Media,
    Monitor,
    Power,
    Note,
    Photos,
    Visualizer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Size {
    Small,
    Medium,
    Large,
    ExtraLarge,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "Written", into = "Written")]
pub struct Widget {
    pub id: WidgetId,
    pub place: Place,
    pub content: Content,
}

#[derive(Serialize, Deserialize)]
struct Written {
    id: WidgetId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    size: Option<Size>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "tidy_some"
    )]
    x: Option<f32>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "tidy_some"
    )]
    y: Option<f32>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "tidy_some"
    )]
    left: Option<f32>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "tidy_some"
    )]
    top: Option<f32>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "tidy_some"
    )]
    width: Option<f32>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "tidy_some"
    )]
    height: Option<f32>,
    #[serde(flatten)]
    content: Content,
}

impl Kind {
    pub const ALL: [Kind; 9] = [
        Kind::Clock,
        Kind::Calendar,
        Kind::Weather,
        Kind::Media,
        Kind::Monitor,
        Kind::Power,
        Kind::Note,
        Kind::Photos,
        Kind::Visualizer,
    ];

    #[must_use]
    pub fn sizes(self) -> &'static [Size] {
        const EVERY: &[Size] = &[Size::Small, Size::Medium, Size::Large, Size::ExtraLarge];
        const UP_TO_LARGE: &[Size] = &[Size::Small, Size::Medium, Size::Large];
        const UP_TO_MEDIUM: &[Size] = &[Size::Small, Size::Medium];
        match self {
            Kind::Clock | Kind::Note | Kind::Photos => EVERY,
            Kind::Calendar | Kind::Weather | Kind::Media | Kind::Monitor => UP_TO_LARGE,
            Kind::Power => UP_TO_MEDIUM,
            Kind::Visualizer => &[],
        }
    }

    #[must_use]
    pub fn default_place(self) -> Place {
        let grid = |size: Size| Place::Grid {
            size,
            spot: Spot::CENTER,
        };
        match self {
            Kind::Calendar | Kind::Power => grid(Size::Small),
            Kind::Clock
            | Kind::Weather
            | Kind::Media
            | Kind::Monitor
            | Kind::Note
            | Kind::Photos => grid(Size::Medium),
            Kind::Visualizer => Place::Free(Frame::STRIP),
        }
    }

    #[must_use]
    pub fn fits(self, size: Size) -> bool {
        self.sizes().contains(&size)
    }
}

impl Size {
    #[must_use]
    pub fn extent(self) -> Extent {
        let (across, down) = match self {
            Size::Small => (1, 1),
            Size::Medium => (2, 1),
            Size::Large => (2, 2),
            Size::ExtraLarge => (4, 2),
        };
        Extent::new(span(across), span(down))
    }
}

fn span(cells: u8) -> f32 {
    let cells = f32::from(cells);
    cells * CELL + (cells - 1.0) * GAP
}

impl Widget {
    #[must_use]
    pub fn new(id: WidgetId, content: Content) -> Widget {
        Widget {
            id,
            place: content.kind().default_place(),
            content,
        }
    }

    #[must_use]
    pub fn kind(&self) -> Kind {
        self.content.kind()
    }

    #[must_use]
    pub fn rect(&self, area: &Area) -> Rect {
        self.place.rect(area)
    }

    pub(super) fn sanitized(mut self) -> Widget {
        self.place = self.place.sanitized(self.kind());
        self.content = self.content.sanitized();
        self
    }
}

impl From<Written> for Widget {
    fn from(written: Written) -> Widget {
        let place = match written.content.kind().default_place() {
            Place::Grid { size, spot } => Place::Grid {
                size: written.size.unwrap_or(size),
                spot: Spot {
                    x: written.x.unwrap_or(spot.x),
                    y: written.y.unwrap_or(spot.y),
                },
            },
            Place::Free(frame) => Place::Free(Frame {
                left: written.left.unwrap_or(frame.left),
                top: written.top.unwrap_or(frame.top),
                width: written.width.unwrap_or(frame.width),
                height: written.height.unwrap_or(frame.height),
            }),
        };
        Widget {
            id: written.id,
            place,
            content: written.content,
        }
    }
}

impl From<Widget> for Written {
    fn from(widget: Widget) -> Written {
        let mut written = Written {
            id: widget.id,
            size: None,
            x: None,
            y: None,
            left: None,
            top: None,
            width: None,
            height: None,
            content: widget.content,
        };
        match widget.place {
            Place::Grid { size, spot } => {
                written.size = Some(size);
                written.x = Some(spot.x);
                written.y = Some(spot.y);
            }
            Place::Free(frame) => {
                written.left = Some(frame.left);
                written.top = Some(frame.top);
                written.width = Some(frame.width);
                written.height = Some(frame.height);
            }
        }
        written
    }
}

fn tidy_some<S: Serializer>(value: &Option<f32>, serializer: S) -> Result<S::Ok, S::Error> {
    match value {
        Some(value) => tidy(value, serializer),
        None => serializer.serialize_none(),
    }
}
