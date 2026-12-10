#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("rigid-body simulation failed")]
    World(#[from] rikka_physics_world::Error),
    #[error("bone simulation rate must be between 15 and 480 Hz, got {0}")]
    Rate(f32),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
