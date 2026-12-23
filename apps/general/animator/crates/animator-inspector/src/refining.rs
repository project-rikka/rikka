use animator_refine::Recipe;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Findings {
    pub is_current: bool,
    pub shows_original: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Refining {
    pub running: Option<f32>,
    pub findings: Option<Findings>,
}

pub trait RefineEditing {
    fn refining(&self) -> Option<Refining>;
    fn recipe(&self) -> Recipe;
    fn knows_body_shape(&self) -> bool;
    fn set_recipe(&mut self, recipe: Recipe);
    fn refine_motion(&mut self);
    fn stop_refining(&mut self);
    fn show_original(&mut self, on: bool);
    fn restore_original(&mut self);
}
