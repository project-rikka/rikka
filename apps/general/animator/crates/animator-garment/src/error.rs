#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the garment has no triangles to take off")]
    Empty,
    #[error("the garment model is invalid: {0}")]
    Model(#[from] rikka_model_core::Error),
    #[error("the settled shape holds {held} vertices but the garment has {wanted}")]
    ShapeSize { held: usize, wanted: usize },
    #[error("the settled shape is damaged")]
    DamagedShape,
    #[error("invalid hanging grip")]
    InvalidGrip,
    #[error("invalid hang point")]
    InvalidHang,
    #[error("the garment names no material")]
    Unnamed,
    #[error("cannot build the garment's cloth: {0}")]
    Cloth(#[from] rikka_physics_tailor::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
