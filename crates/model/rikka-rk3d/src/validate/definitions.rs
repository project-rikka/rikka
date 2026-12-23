use glam::Quat;

use super::report::{Problem, Report};
use crate::PARALLEL;
use crate::document::{
    AlphaMode, Animation, Bone, Constraint, Curve, CurveKey, Document, Expression, ImageFormat,
    Materials, MmdPart, Overlap, Part, PhysBone, Relation, Rule,
};
use crate::mesh;
use crate::reference::{PartRef, Scope};
use crate::store::layout;

const UNIT_TOLERANCE: f32 = 1e-3;

pub(super) fn check(document: &Document, report: &mut Report) {
    let mut values = Values {
        report,
        document: String::new(),
    };
    values.body(document);
    values.model(document);
    for owner in document.owners() {
        if let Some(materials) = document.materials_of(&owner) {
            values.document = layout::materials(&owner);
            values.materials(materials);
        }
    }
    for (key, outfit) in &document.outfits {
        values.document = layout::outfit(key);
        values.overlaps(&outfit.definition.overlaps);
        for (shape, value) in &outfit.definition.body {
            values.finite(shape, &[*value]);
        }
    }
    let parts: Vec<(PartRef, &Part)> = document.parts().collect();
    let found = PARALLEL.grain(1).map(&parts, |(_, part)| broken(part));
    for ((place, part), broken) in parts.iter().zip(found) {
        values.part(place, part, broken);
    }
}

fn broken(part: &Part) -> Vec<(String, String)> {
    let slots = part.definition.materials.len();
    let meshes = std::iter::once((String::new(), &part.mesh)).chain(
        part.levels
            .iter()
            .map(|(level, mesh)| (format!("levels/{level}/"), mesh)),
    );
    let mut found = Vec::new();
    for (prefix, mesh) in meshes {
        mesh::check(mesh, &mut |array, reason| {
            found.push((format!("{prefix}{array}"), reason));
        });
        let face_materials = || format!("{prefix}face-materials");
        if slots == 0 && mesh.face_count() > 0 {
            let reason = "the part has no material slot for its faces";
            found.push((face_materials(), reason.to_owned()));
        }
        let missing = mesh
            .face_materials
            .iter()
            .find(|&&slot| usize::from(slot) >= slots.max(1));
        if let Some(slot) = missing {
            let reason = format!("material slot {slot} of {slots} does not exist");
            found.push((face_materials(), reason));
        }
        if !mesh.face_materials.is_empty() && mesh.face_materials.iter().all(|&slot| slot == 0) {
            let reason = "is all 0 and must be left out";
            found.push((face_materials(), reason.to_owned()));
        }
    }
    found
}

struct Values<'r> {
    report: &'r mut Report,
    document: String,
}

impl Values<'_> {
    fn fail(&mut self, element: impl std::fmt::Display, reason: impl Into<String>) {
        self.report
            .add(Problem::InvalidValue, &self.document, element, reason);
    }

    fn finite(&mut self, element: impl std::fmt::Display, values: &[f32]) {
        if values.iter().any(|value| !value.is_finite()) {
            self.fail(element, "a number is not finite");
        }
    }

    fn unit(&mut self, element: impl std::fmt::Display, rotation: Quat) {
        if !rotation.is_finite() || (rotation.length() - 1.0).abs() > UNIT_TOLERANCE {
            self.fail(element, "the rotation is not a unit quaternion");
        }
    }

    fn range(&mut self, element: impl std::fmt::Display, [min, default, max]: [f32; 3]) {
        if !(min <= default && default <= max) {
            self.fail(element, "the default is not between min and max");
        }
    }

    fn body(&mut self, document: &Document) {
        self.document = layout::BODY.to_owned();
        for (key, shape) in &document.body.definition.shapes {
            self.range(key, [shape.min, shape.default, shape.max]);
            for bind in &shape.bones {
                self.unit(key, bind.rotation);
            }
        }
        self.document = layout::SKELETON.to_owned();
        self.bones(&document.body.skeleton.bones);
        self.constraints(&document.body.skeleton.constraints);
        self.document = layout::EXPRESSIONS.to_owned();
        for expression in &document.body.expressions {
            self.expression(expression);
        }
    }

    fn model(&mut self, document: &Document) {
        self.document = layout::POSES.to_owned();
        for (key, pose) in &document.poses {
            for transform in pose.bones.values() {
                self.unit(key, transform.rotation);
            }
        }
        self.document = layout::APPROVALS.to_owned();
        if !document
            .approvals
            .is_sorted_by(|one, other| one.place() < other.place())
        {
            self.fail("", "approvals are out of order or repeated");
        }
        for (key, animation) in &document.animations {
            self.document = layout::animation(key);
            self.animation(animation);
        }
        self.document = layout::VRCHAT.to_owned();
        if let Some(menu) = document
            .targets
            .vrchat
            .as_ref()
            .and_then(|vrchat| vrchat.menu.as_ref())
            && !menu.outfits.contains(&menu.first)
        {
            self.fail("menu", "the first outfit is not in the menu");
        }
    }

    fn bones(&mut self, bones: &[Bone]) {
        for bone in bones {
            self.unit(&bone.key, bone.rotation);
        }
    }

    fn constraints(&mut self, constraints: &[Constraint]) {
        for constraint in constraints {
            let key = &constraint.key;
            match &constraint.rule {
                Rule::Rotation {
                    at_rest, offset, ..
                }
                | Rule::Aim {
                    at_rest, offset, ..
                }
                | Rule::LookAt {
                    at_rest, offset, ..
                } => {
                    self.unit(key, *at_rest);
                    self.unit(key, *offset);
                }
                Rule::Parent {
                    sources,
                    rotation_at_rest,
                    ..
                } => {
                    self.unit(key, *rotation_at_rest);
                    for source in sources {
                        self.unit(key, source.rotation_offset);
                    }
                }
                Rule::Roll { axis, .. } => {
                    if (axis.length() - 1.0).abs() > UNIT_TOLERANCE {
                        self.fail(key, "the axis is not a unit vector");
                    }
                }
                Rule::Ik { links, .. } => {
                    for link in links {
                        if let Some(limits) = link.limits
                            && limits.lower.cmpgt(limits.upper).any()
                        {
                            self.fail(key, format!("the limits of \"{}\" cross", link.bone));
                        }
                    }
                }
                Rule::Position { .. } | Rule::Scale { .. } | Rule::Grant { .. } => {}
            }
        }
    }

    fn expression(&mut self, expression: &Expression) {
        for bind in &expression.materials {
            let (expected, actual) = (bind.property.width(), bind.value.len());
            if expected != actual {
                self.fail(
                    &expression.key,
                    format!("a material value has {actual} numbers, expected {expected}"),
                );
            }
        }
        for bind in &expression.bones {
            self.unit(&expression.key, bind.rotation);
        }
    }

    fn animation(&mut self, animation: &Animation) {
        for (at, channel) in animation.channels.iter().enumerate() {
            let element = format!("channel {at}");
            if channel.times.is_empty() || !channel.times.is_sorted_by(|one, other| one < other) {
                self.fail(&element, "times do not rise");
            }
            let expected = channel.expected_values();
            if channel.values.len() != expected {
                let actual = channel.values.len();
                self.fail(
                    &element,
                    format!("has {actual} values, expected {expected}"),
                );
            }
        }
    }

    fn materials(&mut self, materials: &Materials) {
        for (key, material) in &materials.materials {
            if material.cutoff.is_some() != (material.alpha == AlphaMode::Mask) {
                self.fail(key, "a cutoff belongs to masked materials and only to them");
            }
        }
        for (key, image) in &materials.images {
            let detected = ImageFormat::detect(&image.bytes);
            if detected != Some(image.format) {
                let reason = match detected {
                    Some(format) => {
                        format!("is said to be {:?} but is {format:?}", image.format)
                    }
                    None => format!("does not look like {:?}", image.format),
                };
                self.report
                    .add(Problem::BrokenImage, &self.document, key, reason);
            }
        }
    }

    fn overlaps(&mut self, overlaps: &[Overlap]) {
        for overlap in overlaps {
            let (clearance, depth) = (overlap.clearance, overlap.max_depth);
            let fits = match overlap.relation {
                Relation::Inside | Relation::Outside => depth.is_none(),
                Relation::Touch => clearance.is_none() && depth.is_some(),
                Relation::Through => clearance.is_none(),
                Relation::Ignore => clearance.is_none() && depth.is_none(),
            };
            let is_sound = [clearance, depth]
                .into_iter()
                .flatten()
                .all(|distance| distance.is_finite() && distance >= 0.0);
            if !fits || !is_sound {
                let element = format!("{} against {}", overlap.region, overlap.against);
                self.fail(element, "the distances do not suit the relation");
            }
        }
    }

    fn curve(&mut self, element: impl std::fmt::Display, keys: &[CurveKey]) {
        if !keys.is_sorted_by(|one, other| one.time < other.time) {
            self.fail(element, "the times of a curve do not rise");
        }
    }

    fn physbone(&mut self, element: impl std::fmt::Display + Copy, physbone: &PhysBone) {
        let curves: [&Curve; 11] = [
            &physbone.pull,
            &physbone.spring,
            &physbone.stiffness,
            &physbone.gravity,
            &physbone.gravity_falloff,
            &physbone.immobile,
            &physbone.limit.max_angle_x,
            &physbone.limit.max_angle_z,
            &physbone.max_stretch,
            &physbone.max_squish,
            &physbone.stretch_motion,
        ];
        for curve in curves {
            self.curve(element, &curve.keys);
        }
        for keys in [
            &physbone.radius_keys,
            &physbone.limit.rotation_x_keys,
            &physbone.limit.rotation_y_keys,
            &physbone.limit.rotation_z_keys,
        ] {
            self.curve(element, keys);
        }
    }

    fn mmd(&mut self, mmd: &MmdPart, part: &Part) {
        for body in &mmd.bodies {
            self.unit(&body.key, body.rotation);
        }
        for joint in &mmd.joints {
            self.unit(&joint.key, joint.rotation);
        }
        for body in &mmd.soft_bodies {
            let mut points = body
                .anchors
                .iter()
                .map(|anchor| anchor.point)
                .chain(body.pins.iter().copied());
            if let Some(point) = points.find(|&point| part.mesh.point_index(point).is_none()) {
                let reason = format!("point id {point} does not exist");
                self.report
                    .add(Problem::BrokenReference, &self.document, &body.key, reason);
            }
        }
    }

    fn part(&mut self, place: &PartRef, part: &Part, broken: Vec<(String, String)>) {
        self.document = layout::part(place);
        let definition = &part.definition;
        self.bones(&definition.bones);
        self.constraints(&definition.constraints);
        self.overlaps(&definition.overlaps);
        for swing in &definition.swings {
            if let Some(physbone) = &swing.physbone {
                self.physbone(&swing.key, physbone);
            }
        }
        for contact in &definition.contacts {
            self.unit(&contact.key, contact.rotation);
        }
        if let Some(mmd) = &definition.targets.mmd {
            self.mmd(mmd, part);
        }
        if definition.attach.is_some() && part.mesh.weights.is_some() {
            self.fail("attach", "a mesh with weights is not attached to a bone");
        }
        for (element, reason) in broken {
            self.report
                .add(Problem::BrokenMesh, &self.document, element, reason);
        }
        for slot in &definition.materials {
            if slot.material.scope == Scope::Local {
                self.fail(&slot.key, "the material must be named with its owner");
            }
        }
    }
}
