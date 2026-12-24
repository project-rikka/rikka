use rustc_hash::FxHashSet;

use super::{
    AttributeValues, ColorDeltas, CornerDeltas, CornerId, EdgeFlags, ElementKind, Mesh, MorphShape,
    Skinning,
};
use crate::array::{Array, Element};
use crate::key::Key;

const EARLIEST_ID: u32 = 1;

pub(crate) fn check(mesh: &Mesh, report: &mut dyn FnMut(&str, String)) {
    let mut check = Check {
        mesh,
        report,
        corners: None,
    };
    if check.topology() {
        check.surface();
        check.edges();
        check.weights();
        check.layers();
        check.morphs();
    }
}

struct Check<'a> {
    mesh: &'a Mesh,
    report: &'a mut dyn FnMut(&str, String),
    corners: Option<FxHashSet<CornerId>>,
}

impl Check<'_> {
    fn fail(&mut self, array: &str, reason: impl Into<String>) {
        (self.report)(array, reason.into());
    }

    fn length(&mut self, array: &str, actual: usize, expected: usize) -> bool {
        if actual != expected {
            self.fail(array, format!("has {actual} values, expected {expected}"));
        }
        actual == expected
    }

    fn finite<T: Element>(&mut self, name: &str, array: &Array<T>) {
        if let Some(at) = array.floats().iter().position(|value| !value.is_finite()) {
            let element = at * size_of::<f32>() / size_of::<T>();
            self.fail(name, format!("value {element} is not finite"));
        }
    }

    fn ids(&mut self, name: &str, ids: &[u32], next: u32) -> bool {
        let sorted = ids.is_sorted_by(|one, other| one < other);
        let in_range = ids.first().is_none_or(|&first| first >= EARLIEST_ID)
            && ids.last().is_none_or(|&last| last < next);
        if !sorted {
            self.fail(name, "ids do not rise");
        }
        if !in_range {
            self.fail(name, format!("ids are not within 1 and {next}"));
        }
        sorted && in_range
    }

    fn listed(&mut self, name: &str, ids: &[u32], of: &[u32]) {
        if !ids.is_sorted_by(|one, other| one < other) {
            self.fail(name, "ids do not rise");
        }
        if let Some(id) = ids.iter().find(|id| of.binary_search(id).is_err()) {
            self.fail(name, format!("id {id} does not exist"));
        }
    }

    fn topology(&mut self) -> bool {
        let mesh = self.mesh;
        let points = mesh.point_count();
        let mut sound = self.ids("points", &mesh.points, mesh.next_point_id);
        sound &= self.length("positions", mesh.positions.len(), points);
        self.finite("positions", &mesh.positions);
        sound &= self.ids("faces", &mesh.faces, mesh.next_face_id);
        sound &= self.length(
            "face-offsets",
            mesh.face_offsets.len(),
            mesh.face_count() + 1,
        );
        let offsets = &mesh.face_offsets;
        if offsets.first() != Some(&0)
            || offsets.last().map(|&last| last as usize) != Some(mesh.corner_count())
        {
            self.fail("face-offsets", "do not span the corners");
            return false;
        }
        if let Some(face) = offsets
            .windows(2)
            .position(|pair| u64::from(pair[1]) < u64::from(pair[0]) + 3)
        {
            self.fail(
                "face-offsets",
                format!("face {face} has fewer than 3 corners"),
            );
            return false;
        }
        if let Some(point) = mesh.corners.iter().find(|&&point| point as usize >= points) {
            self.fail(
                "corners",
                format!("point {point} of {points} does not exist"),
            );
            return false;
        }
        if let Some(origin) = mesh.derived_from
            && origin.lineage == mesh.lineage
        {
            self.fail("derived_from", "names the mesh itself");
        }
        sound
    }

    fn surface(&mut self) {
        let mesh = self.mesh;
        let faces = mesh.face_count();
        for face in 0..faces {
            let corners = &mesh.corners[mesh.face_corners(face)];
            let repeats = (0..corners.len())
                .any(|corner| corners[corner] == corners[(corner + 1) % corners.len()]);
            if repeats {
                let id = mesh.faces[face];
                self.fail("corners", format!("face id {id} repeats a point in a row"));
            }
        }
        if !mesh.draw_order.is_empty() && self.length("draw-order", mesh.draw_order.len(), faces) {
            let mut sorted = mesh.draw_order.to_vec();
            sorted.sort_unstable();
            if sorted[..] != mesh.faces[..] {
                self.fail("draw-order", "does not list every face once");
            } else if mesh.draw_order[..] == mesh.faces[..] {
                self.fail("draw-order", "is the order of ids and must be left out");
            }
        }
        if !mesh.face_materials.is_empty() {
            self.length("face-materials", mesh.face_materials.len(), faces);
        }
        self.listed("flat-faces", &mesh.flat_faces, &mesh.faces);
        if !mesh.normals.is_empty() {
            self.length("normals", mesh.normals.len(), mesh.corner_count());
            self.finite("normals", &mesh.normals);
        }
        for (key, region) in &mesh.regions {
            self.listed(&format!("regions/{key}"), &region.faces, &mesh.faces);
        }
    }

    fn edges(&mut self) {
        let mesh = self.mesh;
        self.length("edge-flags", mesh.edge_flags.len(), mesh.edges.len());
        if !mesh.edges.is_sorted_by(|one, other| one < other) {
            self.fail("edges", "do not rise");
        }
        if let Some([a, b]) = mesh.edges.iter().find(|[a, b]| {
            a >= b || mesh.point_index(*a).is_none() || mesh.point_index(*b).is_none()
        }) {
            self.fail(
                "edges",
                format!("{a}-{b} is not a pair of rising point ids"),
            );
        }
        if let Some(flags) = mesh
            .edge_flags
            .iter()
            .find(|&&flags| EdgeFlags::from_bits(flags).is_none())
        {
            self.fail("edge-flags", format!("{flags:#x} is not a flag"));
        }
        let has_attributes = mesh
            .attributes
            .values()
            .any(|attribute| attribute.on == ElementKind::Edge);
        let has_plain = mesh.edge_flags.contains(&0);
        if has_plain && !has_attributes && mesh.edge_flags.len() == mesh.edges.len() {
            let sides = mesh.face_edges();
            let plain = mesh
                .edges
                .iter()
                .zip(mesh.edge_flags.iter())
                .find(|(edge, flags)| **flags == 0 && sides.contains(*edge));
            if let Some(([a, b], _)) = plain {
                self.fail(
                    "edges",
                    format!("{a}-{b} says nothing and must be left out"),
                );
            }
        }
    }

    fn weights(&mut self) {
        let mesh = self.mesh;
        let points = mesh.point_count();
        if !mesh.skinning.is_empty() && self.length("skinning", mesh.skinning.len(), points) {
            if mesh.skinning.iter().all(|&code| code == 0) {
                self.fail("skinning", "is all linear and must be left out");
            }
            if let Some(code) = mesh
                .skinning
                .iter()
                .find(|&&code| Skinning::from_code(code).is_none())
            {
                self.fail("skinning", format!("{code} is not a way to blend"));
            }
        }
        if !mesh.outline_scale.is_empty() {
            self.length("outline-scale", mesh.outline_scale.len(), points);
            self.finite("outline-scale", &mesh.outline_scale);
            if mesh.outline_scale.iter().all(|&scale| scale == 1.0) {
                self.fail("outline-scale", "is all 1 and must be left out");
            }
        }
        let spherical = &mesh.spherical;
        self.listed("spherical/points", &spherical.points, &mesh.points);
        for (name, values) in [
            ("spherical/centers", &spherical.centers),
            ("spherical/first-radii", &spherical.first_radii),
            ("spherical/second-radii", &spherical.second_radii),
        ] {
            self.length(name, values.len(), spherical.points.len());
            self.finite(name, values);
        }
        let blended: Vec<u32> = mesh
            .points
            .iter()
            .zip(mesh.skinning.iter())
            .filter(|(_, code)| **code == Skinning::Spherical as u8)
            .map(|(&point, _)| point)
            .collect();
        if blended[..] != spherical.points[..] {
            self.fail(
                "spherical/points",
                "differ from the points that blend spherically",
            );
        }

        let Some(weights) = &mesh.weights else {
            return;
        };
        let offsets = &weights.offsets;
        let influences = weights.values.len();
        self.finite("weights", &weights.values);
        if !self.length("weight-offsets", offsets.len(), points + 1)
            || !self.length("weight-bones", weights.bones.len(), influences)
        {
            return;
        }
        if offsets.first() != Some(&0)
            || offsets.last().map(|&last| last as usize) != Some(influences)
            || !offsets.is_sorted()
        {
            return self.fail("weight-offsets", "do not span the weights");
        }
        let joints = weights.joints.len();
        if let Some(joint) = weights
            .bones
            .iter()
            .find(|&&joint| joint as usize >= joints)
        {
            self.fail(
                "weight-bones",
                format!("joint {joint} of {joints} does not exist"),
            );
        }
        if weights.values.contains(&0.0) {
            self.fail("weights", "hold a zero that must be left out");
        }
        let distinct: FxHashSet<_> = weights.joints.iter().collect();
        if distinct.len() != joints {
            self.fail("joints", "name a bone twice");
        }
        for point in 0..points {
            let row = &weights.bones[offsets[point] as usize..offsets[point + 1] as usize];
            if !row.is_sorted_by(|one, other| one < other) {
                let id = mesh.points[point];
                self.fail(
                    "weight-bones",
                    format!("point id {id} lists joints out of order"),
                );
            }
        }
    }

    fn unique<'k>(&mut self, name: &str, keys: impl Iterator<Item = &'k Key>) {
        let mut seen = FxHashSet::default();
        for key in keys {
            if !seen.insert(key) {
                self.fail(&format!("{name}/{key}"), "is used twice");
            }
        }
    }

    fn layers(&mut self) {
        let mesh = self.mesh;
        self.unique("uv", mesh.uv_maps.iter().map(|map| &map.key));
        for map in &mesh.uv_maps {
            let name = format!("uv/{}", map.key);
            self.length(&name, map.values.len(), mesh.corner_count());
            self.finite(&name, &map.values);
            if !map.pins.is_empty() {
                let name = format!("uv-pins/{}", map.key);
                self.length(&name, map.pins.len(), mesh.corner_count());
                if map.pins.iter().any(|&pin| pin > 1) {
                    self.fail(&name, "holds a value besides 0 and 1");
                }
            }
        }
        self.unique("colors", mesh.colors.iter().map(|layer| &layer.key));
        for layer in &mesh.colors {
            let name = format!("colors/{}", layer.key);
            self.length(&name, layer.values.len(), mesh.element_count(layer.on));
            self.finite(&name, &layer.values);
            if !matches!(layer.on, ElementKind::Point | ElementKind::Corner) {
                self.fail(&name, "colours belong to points or corners");
            }
        }
        for (key, attribute) in &mesh.attributes {
            let name = format!("attributes/{key}");
            let expected = mesh.element_count(attribute.on);
            self.length(&name, attribute.values.len(), expected);
            match &attribute.values {
                AttributeValues::Bool(values) => {
                    if values.iter().any(|&value| value > 1) {
                        self.fail(&name, "holds a value besides 0 and 1");
                    }
                }
                AttributeValues::Integer(_) => {}
                AttributeValues::Float(values) => self.finite(&name, values),
                AttributeValues::Float2(values) => self.finite(&name, values),
                AttributeValues::Float3(values) => self.finite(&name, values),
                AttributeValues::Color(values) => self.finite(&name, values),
            }
        }
    }

    fn corner_deltas<T: Element>(&mut self, name: &str, deltas: &CornerDeltas<T>) {
        self.length(name, deltas.values.len(), deltas.corners.len());
        self.finite(name, &deltas.values);
        if !deltas.corners.is_sorted_by(|one, other| one < other) {
            self.fail(name, "corners do not rise");
        }
        if deltas.corners.is_empty() {
            return;
        }
        let mesh = self.mesh;
        let known = self
            .corners
            .get_or_insert_with(|| mesh.corner_ids().into_iter().collect());
        let missing = deltas
            .corners
            .iter()
            .find(|corner| !known.contains(*corner));
        if let Some([face, point, occurrence]) = missing {
            let reason = format!("corner {face}:{point}:{occurrence} does not exist");
            self.fail(name, reason);
        }
    }

    fn shape(&mut self, name: &str, shape: &MorphShape) {
        let mesh = self.mesh;
        self.listed(name, &shape.points, &mesh.points);
        self.length(name, shape.positions.len(), shape.points.len());
        self.finite(name, &shape.positions);
        self.corner_deltas(&format!("{name}/normals"), &shape.normals);
        for (key, deltas) in &shape.uvs {
            let name = format!("{name}/uv/{key}");
            if mesh.uv_map(key.as_str()).is_none() {
                self.fail(&name, "the mesh has no such UV map");
            }
            self.corner_deltas(&name, deltas);
        }
        for (key, deltas) in &shape.colors {
            let name = format!("{name}/colors/{key}");
            let on = mesh
                .colors
                .iter()
                .find(|layer| layer.key == *key)
                .map(|layer| layer.on);
            match (on, deltas) {
                (Some(ElementKind::Point), ColorDeltas::Points { points, values }) => {
                    self.listed(&name, points, &mesh.points);
                    self.length(&name, values.len(), points.len());
                    self.finite(&name, values);
                }
                (Some(ElementKind::Corner), ColorDeltas::Corners(deltas)) => {
                    self.corner_deltas(&name, deltas);
                }
                _ => self.fail(&name, "the mesh has no such colour layer"),
            }
        }
    }

    fn morphs(&mut self) {
        let mesh = self.mesh;
        self.unique("morphs", mesh.morphs.iter().map(|morph| &morph.key));
        for morph in &mesh.morphs {
            let name = format!("morphs/{}", morph.key);
            let in_order = morph.min <= morph.default && morph.default <= morph.max;
            if ![morph.min, morph.default, morph.max]
                .iter()
                .all(|value| value.is_finite())
                || !in_order
            {
                self.fail(&name, "default is not between min and max");
            }
            self.shape(&name, &morph.shape);
            for (key, between) in &morph.between {
                let name = format!("{name}/between/{key}");
                if !(between.weight > 0.0 && between.weight < 1.0) {
                    self.fail(&name, "weight is not between 0 and 1");
                }
                self.shape(&name, &between.shape);
            }
        }
    }
}
