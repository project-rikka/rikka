use rikka_spline::Spline;

use crate::descriptor::{Descriptor, Value};
use crate::style::fields::{flag, number};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContourPoint {
    pub input: f64,
    pub output: f64,
    pub corner: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Contour {
    pub name: String,
    pub points: Vec<ContourPoint>,
}

impl Default for Contour {
    fn default() -> Self {
        Self::linear()
    }
}

impl Contour {
    pub fn linear() -> Self {
        Self {
            name: "Linear".to_owned(),
            points: vec![
                ContourPoint {
                    input: 0.0,
                    output: 0.0,
                    corner: false,
                },
                ContourPoint {
                    input: 255.0,
                    output: 255.0,
                    corner: false,
                },
            ],
        }
    }

    pub fn is_linear(&self) -> bool {
        self.points.len() == 2
            && self.points[0].input == 0.0
            && self.points[0].output == 0.0
            && self.points[1].input == 255.0
            && self.points[1].output == 255.0
    }

    pub fn from_descriptor(descriptor: &Descriptor) -> Self {
        let points = descriptor
            .list("Crv ")
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_descriptor)
                    .map(|point| ContourPoint {
                        input: number(point, "Hrzn", 0.0),
                        output: number(point, "Vrtc", 0.0),
                        corner: !flag(point, "Cnty", true),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut contour = Self {
            name: descriptor.string("Nm  ").unwrap_or_default().to_owned(),
            points,
        };
        if contour.points.len() < 2 {
            contour.points = Contour::linear().points;
        }
        contour
    }

    pub fn to_descriptor(&self) -> Descriptor {
        let points = self
            .points
            .iter()
            .map(|point| {
                let mut descriptor = Descriptor::new("CrPt")
                    .with("Hrzn", point.input)
                    .with("Vrtc", point.output);
                if point.corner {
                    descriptor.set("Cnty", false);
                }
                Value::Descriptor(descriptor)
            })
            .collect::<Vec<_>>();
        Descriptor::new("ShpC")
            .with("Nm  ", self.name.as_str())
            .with("Crv ", Value::List(points))
    }

    pub fn table(&self) -> [f32; 256] {
        let curve = Spline::from_points(
            self.points
                .iter()
                .map(|point| (point.input / 255.0, point.output / 255.0)),
        );
        let mut table = [0.0f32; 256];
        for (index, slot) in table.iter_mut().enumerate() {
            *slot = curve.evaluate(index as f64 / 255.0).clamp(0.0, 1.0) as f32;
        }
        table
    }
}
