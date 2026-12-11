use animator_body::Side;
use animator_cast::{FigureId, PropRole, SurfacePurpose};
use animator_screen::{Display, Fit, SourceKind, SurfaceRole};
use animator_ui::ScreenPick;

#[derive(Clone, Debug, PartialEq)]
pub struct ScreenRow {
    pub surface: String,
    pub display: Display,
    pub brightness: f32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceSuggestion {
    pub material: u32,
    pub name: String,
    pub role: SurfaceRole,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ScreenChange {
    Source(SourceKind),
    Camera(String),
    ChooseFile,
    StartHere,
    Speed(f32),
    Looping(bool),
    Fit(Fit),
    Brightness(f32),
    Stop,
}

pub trait ScreenEditing {
    fn screens_of(&self, role: PropRole) -> Vec<ScreenRow>;
    fn camera_names(&self) -> Vec<String>;
    fn held_camera(&self, role: PropRole) -> Option<String>;
    fn change_screen(&mut self, role: PropRole, screen: usize, change: ScreenChange);
    fn surface_suggestions(&self, role: PropRole) -> Vec<SurfaceSuggestion>;
    fn use_suggestion(&mut self, role: PropRole, suggestion: &SurfaceSuggestion);
    fn choose_screen_surface(&mut self, role: PropRole, pick: ScreenPick);
    fn hold_in_hand(&mut self, role: PropRole, figure: FigureId, side: Side);
}

pub trait SurfacePicking {
    fn pick_surface(&mut self, purpose: SurfacePurpose);
    fn picking_surface(&self) -> Option<SurfacePurpose>;
    fn cancel_surface_pick(&mut self);
}
