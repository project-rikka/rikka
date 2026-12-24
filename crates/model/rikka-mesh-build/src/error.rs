#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum Error {
    #[error("nothing is selected")]
    Nothing,

    #[error("a surface needs at least {needed} {what}, not {given}")]
    TooFew {
        what: &'static str,
        needed: usize,
        given: usize,
    },

    #[error("section {section} has {given} points where the others have {expected}")]
    UnevenSections {
        section: usize,
        given: usize,
        expected: usize,
    },

    #[error("the rim is not one closed loop")]
    OpenRim,

    #[error("both rims must be closed, or both open")]
    MixedRims,

    #[error("a grid needs an even number of rim points, at least 4, not {0}")]
    OddRim(usize),

    #[error("no quads lie across this edge")]
    NoRing,

    #[error("the edge does not lie on a rim")]
    NotOnRim,

    #[error("pin at least one point")]
    NoPins,

    #[error("the deformation did not settle")]
    Unsettled,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
