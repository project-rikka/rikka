use std::sync::Arc;

use rikka_model_core::glam::Vec3;
use rikka_model_core::{Extension, ModelBuilder, NodeId, RigFacts};
use rikka_physics_bones::RigSource;

use crate::support::{Run, node, rig_of};

#[derive(Clone)]
struct Swinging(Vec<NodeId>);

impl Extension for Swinging {
    const NAME: &'static str = "swinging";

    fn describe_rig(&self, facts: &mut RigFacts) {
        facts.swinging.extend(&self.0);
    }
}

#[test]
fn swinging_bones_without_physics_data_get_generated_bodies_that_sag() {
    let mut builder = ModelBuilder::new();
    let root = builder.add_node(node("root", None, Vec3::new(0.0, 1.5, 0.0)));
    let first = builder.add_node(node("strand0", Some(root), Vec3::new(0.1, 0.0, 0.0)));
    let second = builder.add_node(node("strand1", Some(first), Vec3::new(0.1, 0.0, 0.0)));
    let tip = builder.add_node(node("strand2", Some(second), Vec3::new(0.1, 0.0, 0.0)));
    let mut model = builder.finish().expect("a strand is a model");
    model.extensions.insert(Swinging(vec![first, second, tip]));
    let model = Arc::new(model);

    let rig = rig_of(&model);
    assert_eq!(rig.source(), RigSource::Swings);
    assert_eq!(rig.driven_nodes(), &[first, second, tip]);

    let mut run = Run::new(model);
    let rest = run.shown(tip);
    run.steps(240);
    let hung = run.shown(tip);
    assert!(hung.is_finite());
    assert!(
        hung.y < rest.y - 0.01,
        "the strand sags from {rest} to {hung}"
    );
}
