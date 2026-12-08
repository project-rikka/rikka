const QP_PER_OCTAVE: f64 = 6.0;
const RISING: f64 = 0.7;
const FALLING: f64 = 0.2;
const INTRA_PRIOR: f64 = 1.5;
const PREDICTED_PRIOR: f64 = 0.15;
const REFINE_PRIOR: f64 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Class {
    Intra,
    Predicted,
    Refine { from: u8 },
}

#[derive(Debug)]
pub(crate) struct Model {
    pixels: f64,
    intra: f64,
    predicted: f64,
    refine: f64,
}

impl Model {
    pub(crate) fn new(pixels: u32) -> Model {
        Model {
            pixels: f64::from(pixels.max(1)),
            intra: INTRA_PRIOR.ln(),
            predicted: PREDICTED_PRIOR.ln(),
            refine: REFINE_PRIOR.ln(),
        }
    }

    pub(crate) fn bytes(&self, class: Class, qp: u8) -> f64 {
        self.complexity(class).exp() * self.pixels * detail(class, qp)
    }

    pub(crate) fn qp_for(&self, class: Class, bytes: f64) -> f64 {
        let scale = self.complexity(class).exp() * self.pixels / bytes.max(1.0);
        QP_PER_OCTAVE * scale.log2()
    }

    pub(crate) fn learn(&mut self, class: Class, qp: u8, bytes: usize) {
        let detail = detail(class, qp);
        if bytes == 0 || detail <= 0.0 {
            return;
        }
        let seen = (bytes as f64 / (self.pixels * detail)).ln();
        let complexity = self.complexity_mut(class);
        let weight = match seen > *complexity {
            true => RISING,
            false => FALLING,
        };
        *complexity += weight * (seen - *complexity);
    }

    fn complexity(&self, class: Class) -> f64 {
        match class {
            Class::Intra => self.intra,
            Class::Predicted => self.predicted,
            Class::Refine { .. } => self.refine,
        }
    }

    fn complexity_mut(&mut self, class: Class) -> &mut f64 {
        match class {
            Class::Intra => &mut self.intra,
            Class::Predicted => &mut self.predicted,
            Class::Refine { .. } => &mut self.refine,
        }
    }
}

fn step(qp: u8) -> f64 {
    (-f64::from(qp) / QP_PER_OCTAVE).exp2()
}

fn detail(class: Class, qp: u8) -> f64 {
    match class {
        Class::Refine { from } => (step(qp) - step(from)).max(0.0),
        _ => step(qp),
    }
}
