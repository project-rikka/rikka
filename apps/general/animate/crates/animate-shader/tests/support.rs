use std::sync::Arc;

use animate_look::shared_library;
use rikka_shader_graph::Library;

pub(crate) fn library() -> Arc<Library> {
    Arc::new(shared_library().clone())
}
