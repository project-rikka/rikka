use std::fmt;

use glam::Vec3;

/// How bad a finding is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// Broken, or visibly wrong.
    Error,
    /// Worth a look.
    Warning,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Contradiction,
    /// Edges, faces and points that cannot belong to a clean surface.
    BrokenMesh,
    InsideOut,
    SelfCrossing,
    Hole,
    Sinks,
    /// A few points sink a little in a pose, which hardly anybody sees.
    Grazes,
    Tears,
    NoWeights,
    TooManyBones,
    TooManyTriangles,
    NoUv,
    BadUv,
    Loose,
    WithoutEffect,
}

impl Kind {
    #[must_use]
    pub fn level(self) -> Level {
        match self {
            Kind::Contradiction
            | Kind::BrokenMesh
            | Kind::InsideOut
            | Kind::SelfCrossing
            | Kind::Hole
            | Kind::Sinks
            | Kind::Tears
            | Kind::NoWeights => Level::Error,
            Kind::Grazes
            | Kind::TooManyBones
            | Kind::TooManyTriangles
            | Kind::NoUv
            | Kind::BadUv
            | Kind::Loose
            | Kind::WithoutEffect => Level::Warning,
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Kind::Contradiction => "contradiction",
            Kind::BrokenMesh => "broken mesh",
            Kind::InsideOut => "inside out",
            Kind::SelfCrossing => "cuts itself",
            Kind::Hole => "hole",
            Kind::Sinks => "sinks in",
            Kind::Grazes => "grazes",
            Kind::Tears => "tears",
            Kind::NoWeights => "no weights",
            Kind::TooManyBones => "too many bones",
            Kind::TooManyTriangles => "too many triangles",
            Kind::NoUv => "no UV",
            Kind::BadUv => "bad UV",
            Kind::Loose => "loose",
            Kind::WithoutEffect => "without effect",
        }
    }
}

/// One thing that is wrong, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub kind: Kind,
    /// The part, outfit or document it was found in.
    pub place: String,
    pub what: String,
    pub at: Option<Vec3>,
    /// The poses it shows in, the worst first.
    pub poses: Vec<String>,
    /// How much of it there is, to compare findings of one kind.
    pub amount: f32,
    /// The other part, where two are involved.
    pub against: Option<String>,
}

impl Finding {
    pub(crate) fn new(kind: Kind, place: &str, what: impl Into<String>) -> Finding {
        Finding {
            kind,
            place: place.to_owned(),
            what: what.into(),
            at: None,
            poses: Vec::new(),
            amount: 0.0,
            against: None,
        }
    }

    #[must_use]
    pub fn level(&self) -> Level {
        self.kind.level()
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} — {}: {}", self.kind.name(), self.place, self.what)?;
        if let Some(at) = self.at {
            write!(f, " near [{:.3}, {:.3}, {:.3}]", at.x, at.y, at.z)?;
        }
        match self.poses.is_empty() {
            true => Ok(()),
            false => write!(f, " ({})", self.poses.join(", ")),
        }
    }
}

/// Folds what is wrong in several poses into one finding that shows the worst.
pub(crate) fn worst_poses(findings: Vec<Finding>) -> Vec<Finding> {
    let mut folded: Vec<Finding> = Vec::new();
    let mut findings = findings;
    findings.sort_by(|a, b| b.amount.total_cmp(&a.amount));
    for finding in findings {
        let known = folded.iter_mut().find(|known| {
            (known.kind, &known.place, &known.against)
                == (finding.kind, &finding.place, &finding.against)
        });
        match known {
            Some(known) => known.poses.extend(finding.poses),
            None => folded.push(finding),
        }
    }
    folded
}
