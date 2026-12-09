use std::sync::{Arc, LazyLock};

use animator_body::Body;
use rikka_humanoid::Anatomy;
use rikka_mmd::standard_skeleton;
use rikka_model_core::Model;

use super::Performer;

pub(crate) static STANDARD: LazyLock<Performer> = LazyLock::new(|| {
    let model = Arc::new(standard_skeleton());
    let body = Body::from_anatomy(&model, &Anatomy::recognize(&model))
        .expect("the standard MMD skeleton maps to a whole humanoid");
    Performer {
        model,
        body: Arc::new(body),
    }
});

#[must_use]
pub fn standard_figure() -> (&'static Arc<Model>, &'static Arc<Body>) {
    (&STANDARD.model, &STANDARD.body)
}
