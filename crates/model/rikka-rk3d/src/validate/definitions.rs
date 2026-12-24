use glam::{Quat, Vec3, Vec4};

use super::report::{Problem, Report};
use crate::PARALLEL;
use crate::document::{
    AlphaMode, Animation, Bone, ColorStop, Constraint, Curve, CurveKey, Document, Expression,
    ImageFormat, Materials, MeshPlace, MmdPart, Modifier, ModifierOperation, Outline, Overlap,
    Paint, PaintNode, PaintView, Part, PhysBone, Relation, Rule, SurfaceMeasure,
};
use crate::key::Key;
use crate::mesh;
use crate::reference::{PartRef, Scope};
use crate::store::layout;

const UNIT_TOLERANCE: f32 = 1e-3;
const MOST_TEXELS: u32 = 8192;
const MOST_LEVELS: u8 = 6;
const MOST_SEGMENTS: u32 = 100;
const MOST_COPIES: u32 = 1000;
const FINEST_LATTICE: u32 = 64;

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
    let mut found = Vec::new();
    for (place, mesh) in part.meshes() {
        let prefix = match place {
            MeshPlace::Shown => String::new(),
            MeshPlace::Cage => "cage/".to_owned(),
            MeshPlace::Level(level) => format!("levels/{level}/"),
        };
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
            if let Some(paint) = &material.paint {
                self.paint(key, paint);
                for slot in paint.outputs.keys() {
                    if !material.textures.contains_key(slot) {
                        self.fail(key, format!("paints {slot:?} but has no such texture"));
                    }
                }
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

    fn paint(&mut self, material: &Key, paint: &Paint) {
        if !(1..=MOST_TEXELS).contains(&paint.size) {
            self.fail(
                material,
                format!("a painting is 1 to {MOST_TEXELS} texels wide"),
            );
        }
        if let Err(node) = paint.order() {
            let reason = "the painting has no such node, or the node reads itself";
            self.fail(format!("{material}#{node}"), reason);
        }
        for (key, node) in &paint.nodes {
            self.paint_node(&format!("{material}#{key}"), node);
        }
    }

    fn paint_node(&mut self, element: &str, node: &PaintNode) {
        match node {
            PaintNode::Color { color } => self.finite(element, &color.to_array()),
            PaintNode::Image { .. } | PaintNode::Region { .. } => {}
            PaintNode::Projection {
                view, most_angle, ..
            } => {
                self.view(element, view);
                self.finite(element, &[*most_angle]);
            }
            PaintNode::Shape {
                view,
                outline,
                line,
                softness,
                color,
                most_angle,
            } => {
                self.view(element, view);
                self.finite(element, &[*softness, *most_angle, line.unwrap_or(0.0)]);
                self.finite(element, &color.to_array());
                match outline {
                    Outline::Ellipse {
                        center,
                        radii,
                        angle,
                    } => self.finite(element, &[center.x, center.y, radii.x, radii.y, *angle]),
                    Outline::Polygon { points, closed } => {
                        let values: Vec<f32> =
                            points.iter().flat_map(|point| point.to_array()).collect();
                        self.finite(element, &values);
                        if points.len() < if *closed { 3 } else { 2 } {
                            self.fail(element, "the outline has too few points");
                        }
                    }
                }
            }
            PaintNode::Stroke {
                points,
                softness,
                color,
                ..
            } => {
                let values: Vec<f32> = points
                    .iter()
                    .flat_map(|point| {
                        [
                            point.width,
                            point.position.x,
                            point.position.y,
                            point.position.z,
                        ]
                    })
                    .collect();
                self.finite(element, &values);
                self.finite(element, &color.to_array());
                self.finite(element, &[*softness]);
                if points.is_empty() {
                    self.fail(element, "the stroke has no points");
                }
            }
            PaintNode::Gradient {
                from, to, stops, ..
            } => {
                self.finite(element, &from.to_array());
                self.finite(element, &to.to_array());
                self.stops(element, stops);
            }
            PaintNode::Noise { size, stops, .. } => {
                self.finite(element, &size.to_array());
                if size.min_element() <= 0.0 {
                    self.fail(element, "noise needs a size above 0");
                }
                self.stops(element, stops);
            }
            PaintNode::Pattern {
                origin,
                turn,
                spacing,
                share,
                softness,
                first,
                second,
                ..
            } => {
                self.finite(element, &origin.to_array());
                self.unit(element, *turn);
                self.finite(element, &[spacing.x, spacing.y, *share, *softness]);
                self.finite(element, &first.to_array());
                self.finite(element, &second.to_array());
                if spacing.min_element() <= 0.0 {
                    self.fail(element, "a pattern needs a spacing above 0");
                }
            }
            PaintNode::Surface { by, stops } => {
                if let SurfaceMeasure::Facing { direction } = by {
                    self.finite(element, &direction.to_array());
                    if *direction == Vec3::ZERO {
                        self.fail(element, "a direction has no length");
                    }
                }
                self.stops(element, stops);
            }
            PaintNode::Ramp { stops, .. } => {
                self.stops(element, stops);
            }
            PaintNode::Adjust {
                hue,
                saturation,
                brightness,
                contrast,
                ..
            } => self.finite(element, &[*hue, *saturation, *brightness, *contrast]),
            PaintNode::Blend { opacity, .. } => self.finite(element, &[*opacity]),
        }
    }

    fn view(&mut self, element: &str, view: &PaintView) {
        self.finite(element, &view.center.to_array());
        self.finite(element, &[view.width, view.height]);
        self.unit(element, view.turn);
        if view.width <= 0.0 || view.height <= 0.0 || view.distance.is_some_and(|far| far <= 0.0) {
            self.fail(element, "the view has no size");
        }
    }

    fn stops(&mut self, element: &str, stops: &[ColorStop]) {
        let values: Vec<f32> = stops
            .iter()
            .flat_map(|stop| [stop.color, Vec4::splat(stop.at)])
            .flat_map(|value| value.to_array())
            .collect();
        self.finite(element, &values);
        if stops.is_empty() || stops.windows(2).any(|pair| pair[0].at > pair[1].at) {
            self.fail(element, "color stops are missing or out of order");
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

    fn modifier(&mut self, modifier: &Modifier) {
        let key = &modifier.key;
        let positive = |length: &f32| *length >= 0.0;
        let share = |value: &f32| (0.0..=1.0).contains(value);
        let angle = |value: &f32| (0.0..=180.0).contains(value);
        let (is_sound, wanted) = match &modifier.operation {
            ModifierOperation::Mirror { merge, .. } => {
                (merge.iter().all(positive), "a distance of 0 or more")
            }
            ModifierOperation::Subdivide { levels, .. } => {
                ((1..=MOST_LEVELS).contains(levels), "between 1 and 6 levels")
            }
            ModifierOperation::Thicken { offset, .. } => {
                ((-1.0..=1.0).contains(offset), "an offset between -1 and 1")
            }
            ModifierOperation::Bevel {
                width,
                segments,
                profile,
                angle: limit,
                ..
            } => (
                positive(width)
                    && (1..=MOST_SEGMENTS).contains(segments)
                    && share(profile)
                    && limit.iter().all(angle),
                "a width of 0 or more, 1 to 100 segments, a profile from 0 to 1 and an angle",
            ),
            ModifierOperation::Repeat { count, merge, .. } => (
                (1..=MOST_COPIES).contains(count) && merge.iter().all(positive),
                "1 to 1000 copies and a distance of 0 or more",
            ),
            ModifierOperation::Weld { distance } => (positive(distance), "a distance of 0 or more"),
            ModifierOperation::Lattice {
                turn,
                size,
                resolution,
                points,
                ..
            } => {
                self.unit(key, *turn);
                let count: usize = resolution.iter().map(|&side| side as usize).product();
                (
                    size.min_element() > 0.0
                        && resolution
                            .iter()
                            .all(|side| (2..=FINEST_LATTICE).contains(side))
                        && points.len() == count,
                    "a size, 2 to 64 points along each side and a place for each",
                )
            }
            ModifierOperation::Simplify { share: kept, .. } => (share(kept), "a share from 0 to 1"),
            ModifierOperation::SharpenEdges { angle: limit } => {
                (angle(limit), "an angle from 0 to 180")
            }
            ModifierOperation::Combine { .. }
            | ModifierOperation::Wrap { .. }
            | ModifierOperation::Triangulate
            | ModifierOperation::WeightNormals { .. } => (true, ""),
        };
        if !is_sound {
            self.fail(key, format!("the modifier needs {wanted}"));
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
        for modifier in part.construction.iter().flat_map(|held| &held.modifiers) {
            self.modifier(modifier);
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
