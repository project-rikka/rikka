use animator_track::Keyframe;
use rikka_keyframe::Framed;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Cut {
    #[default]
    Scene,
    Item(String),
}

impl Cut {
    pub const SCENE: &'static Cut = &Cut::Scene;

    #[must_use]
    pub fn item(&self) -> Option<&str> {
        match self {
            Self::Item(name) => Some(name),
            Self::Scene => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CutKey {
    pub frame: u32,
    pub cut: Cut,
}

impl CutKey {
    pub const TRACK: &'static str = "cut";
}

impl Framed for CutKey {
    type Frame = u32;

    fn frame(&self) -> u32 {
        self.frame
    }
}

impl Keyframe for CutKey {
    type Id = ();

    fn id(&self) -> &() {
        &()
    }

    fn at_frame(self, frame: u32) -> Self {
        Self { frame, ..self }
    }
}
