use rikka_shader_graph::{GraphError, NodeId};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Graph(#[from] GraphError),
    #[error(transparent)]
    Look(#[from] animator_look::Error),
    #[error("the graph has no output")]
    NoOutput,
    #[error("{0} belongs to a {1} graph")]
    WrongGraph(&'static str, &'static str),
    #[error("{0} is the base of the stack and cannot be added")]
    Base(&'static str),
    #[error("there is no card {0}")]
    NoCard(NodeId),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
