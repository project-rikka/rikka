use std::sync::Arc;

type Render = dyn Fn(&str) -> Option<Arc<[u8]>> + Send + Sync;

#[derive(Clone)]
pub struct Lazy {
    mime_types: Vec<String>,
    render: Arc<Render>,
}

impl Lazy {
    pub fn new(
        mime_types: Vec<String>,
        render: impl Fn(&str) -> Option<Arc<[u8]>> + Send + Sync + 'static,
    ) -> Lazy {
        Lazy {
            mime_types,
            render: Arc::new(render),
        }
    }

    #[must_use]
    pub fn mime_types(&self) -> &[String] {
        &self.mime_types
    }

    #[must_use]
    pub fn offers(&self, mime: &str) -> bool {
        self.mime_types.iter().any(|known| known == mime)
    }

    #[must_use]
    pub fn render(&self, mime: &str) -> Option<Arc<[u8]>> {
        self.offers(mime).then(|| (self.render)(mime)).flatten()
    }
}

impl std::fmt::Debug for Lazy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Lazy")
            .field("mime_types", &self.mime_types)
            .finish_non_exhaustive()
    }
}
