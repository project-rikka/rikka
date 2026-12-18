mod catalog;
mod optimized;

mod support {
    #[path = "graphs.rs"]
    mod graphs;
    #[path = "scene.rs"]
    mod scene;

    pub(crate) use graphs::{LAYERS, compile, layered, one_layer};
    pub(crate) use scene::{
        LIGHT, SIZE, alike, lit, material, pixels, renderer, rgb, sphere, standard,
    };
}
