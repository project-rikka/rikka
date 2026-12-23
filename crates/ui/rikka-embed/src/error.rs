pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("failed to start the embedded display: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to serve the embedded display: {0}")]
    Server(#[from] rikka_compositor_server::Error),
    #[error("failed to compile the embedded keymap: {0}")]
    Keymap(#[from] rikka_compositor_seat::Error),
    #[error("the embedded display stopped")]
    Stopped,
}
