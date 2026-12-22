use std::path::PathBuf;

use paint_document::{Backdrop, Combine, FloodMode, Modify, PlacedImage, Shape, StackOrder};
use rikka_figure::{Affine, Form, TextAlign};
use rikka_image_edit::{
    Anchor, BrushStroke, Flip, Gradient, Intent, Mark, Profile, QuarterTurn, Recipe, Resampling,
};
use rikka_psd::BlendMode;
use rikka_types::{Color, Point};

use crate::masking::MaskOrder;
use crate::object_change::ObjectChange;

#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    pub document: Option<String>,
    pub request: Request,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    Document,
    View(ViewOrder),
    Measure(MeasureOrder),
    History(HistoryOrder),
    Save(SaveOrder),
    Open(PathBuf),
    New(NewOrder),
    Fonts(Option<String>),
    Close { discard: bool },
    Edit(EditOrder),
}

#[derive(Clone, Debug, PartialEq)]
pub struct EditOrder {
    pub name: String,
    pub steps: Vec<Step>,
    pub view: Option<ViewOrder>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub op: &'static str,
    pub change: Change,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Adjust(AdjustStep),
    Draw(DrawStep),
    Select(SelectStep),
    Layer(LayerStep),
    Canvas(CanvasStep),
    Object(ObjectStep),
}

impl Change {
    #[must_use]
    pub fn reshapes(&self) -> bool {
        matches!(self, Change::Canvas(_))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayerRef {
    Index(u32),
    Name(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grid {
    Auto,
    Every(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ViewOrder {
    pub region: Option<Rect>,
    pub longest: u32,
    pub layer: Option<LayerRef>,
    pub grid: Option<Grid>,
    pub selection: Option<bool>,
    pub compare: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Chosen,
    Whole,
    Selection,
    Region(Rect),
}

#[derive(Clone, Debug, PartialEq)]
pub struct MeasureOrder {
    pub area: Option<Area>,
    pub layer: Option<LayerRef>,
    pub points: Vec<(u32, u32)>,
    pub radius: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewOrder {
    pub width: u32,
    pub height: u32,
    pub resolution: f64,
    pub backdrop: Backdrop,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AdjustStep {
    pub recipe: Recipe,
    pub layer: Option<LayerRef>,
    pub mask: Option<MaskOrder>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DrawStep {
    pub layer: Option<LayerRef>,
    pub label: Option<String>,
    pub drawing: Drawing,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Drawing {
    Object(Form),
    Text(TextOrder),
    Marks(Vec<Mark>),
    Strokes(Vec<BrushStroke>),
    Gradient(Gradient),
    Bucket { flood: FloodOrder, color: Color },
    Fill(Color),
    Erase(Color),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placing {
    At { point: (f32, f32), anchor: Anchor },
    Inside { rect: [f32; 4], anchor: Anchor },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Letters {
    pub text: Option<String>,
    pub font: Option<String>,
    pub size: Option<f32>,
    pub weight: Option<u16>,
    pub italic: Option<bool>,
    pub align: Option<TextAlign>,
    pub wrap: Option<Option<u32>>,
    pub antialias: Option<bool>,
    pub color: Option<Color>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextOrder {
    pub letters: Letters,
    pub place: Placing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    Image,
    Layer,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloodOrder {
    pub at: (f32, f32),
    pub tolerance: Option<f32>,
    pub mode: Option<FloodMode>,
    pub sample: Option<Sample>,
    pub antialias: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SelectStep {
    Shape {
        shape: Shape,
        combine: Combine,
    },
    Wand {
        flood: FloodOrder,
        combine: Combine,
    },
    Layer {
        layer: Option<LayerRef>,
        combine: Combine,
    },
    All,
    Nothing,
    Invert,
    Modify(Modify),
    Move {
        dx: i32,
        dy: i32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Moving {
    Above(LayerRef),
    Below(LayerRef),
    Into(LayerRef),
    By(i32),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayerLook {
    pub name: Option<String>,
    pub visible: Option<bool>,
    pub opacity: Option<f32>,
    pub blend: Option<BlendMode>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerTransform {
    pub scale: (f32, f32),
    pub degrees: f32,
    pub offset: Point,
    pub around: Option<Point>,
    pub resampling: Resampling,
}

impl LayerTransform {
    #[must_use]
    pub fn map(&self, center: Point) -> Affine {
        Affine::arranged(
            self.around.unwrap_or(center),
            self.scale,
            self.degrees,
            self.offset,
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum LayerStep {
    New {
        name: String,
        above: Option<LayerRef>,
    },
    Place {
        above: Option<LayerRef>,
        image: PlacedImage,
    },
    Transform {
        layer: Option<LayerRef>,
        transform: LayerTransform,
    },
    Duplicate {
        layer: Option<LayerRef>,
        name: Option<String>,
    },
    Delete {
        layer: Option<LayerRef>,
    },
    Move {
        layer: Option<LayerRef>,
        to: Moving,
    },
    Restyle {
        layer: Option<LayerRef>,
        look: LayerLook,
    },
    MergeDown {
        layer: Option<LayerRef>,
    },
    MergeVisible,
    Flatten,
    FromBackground {
        name: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum CanvasStep {
    Crop(Cropping),
    Resize {
        width: Option<u32>,
        height: Option<u32>,
        resampling: Resampling,
    },
    Extend {
        width: Option<u32>,
        height: Option<u32>,
        anchor: Anchor,
        fill: Option<Color>,
    },
    Rotate {
        degrees: f32,
        resampling: Resampling,
        fill: Option<Color>,
    },
    Turn(QuarterTurn),
    Flip(Flip),
    Convert {
        profile: Profile,
        intent: Intent,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cropping {
    Rect(Rect),
    Selection,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObjectRef {
    Id(u64),
    Label(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ObjectStep {
    Move {
        objects: Vec<ObjectRef>,
        offset: Point,
    },
    Rotate {
        objects: Vec<ObjectRef>,
        degrees: f32,
        around: Option<Point>,
    },
    Set {
        object: ObjectRef,
        change: Box<ObjectChange>,
    },
    Delete {
        objects: Vec<ObjectRef>,
    },
    Stack {
        objects: Vec<ObjectRef>,
        to: StackOrder,
    },
    Duplicate {
        objects: Vec<ObjectRef>,
        offset: Point,
        label: Option<String>,
    },
    Rasterize {
        layer: Option<LayerRef>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryOrder {
    List,
    Undo(u32),
    Redo(u32),
    Revisit(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SaveOrder {
    pub path: Option<PathBuf>,
    pub quality: Option<u8>,
}
