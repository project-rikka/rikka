mod effect_pack;
mod exit;
mod tracing;

mod support {
    #[path = "scene.rs"]
    mod scene;

    pub(crate) use scene::{ambient_frame, flat, quad, renderer};
}
