use rikka_nix::Module;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("failed to read {path} in the {} module: {source}", module.name())]
    Read {
        module: Module,
        path: String,
        #[source]
        source: rikka_nix::Error,
    },
    #[error("failed to write {path} in the {} module: {source}", module.name())]
    Write {
        module: Module,
        path: String,
        #[source]
        source: rikka_nix::Error,
    },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
