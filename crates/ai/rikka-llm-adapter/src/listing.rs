use std::future::Future;

use futures_util::FutureExt;
use futures_util::future::BoxFuture;
use rikka_llm::wire::{ListedModel, lineup};

use crate::adapter::Models;

pub struct Listing {
    asked: BoxFuture<'static, rikka_llm::Result<Vec<ListedModel>>>,
}

impl Listing {
    pub fn new(
        asked: impl Future<Output = rikka_llm::Result<Vec<ListedModel>>> + Send + 'static,
    ) -> Listing {
        Listing {
            asked: asked.boxed(),
        }
    }

    pub(crate) fn described(self) -> Models {
        self.asked.map(|listed| Ok(lineup(listed?))).boxed()
    }
}

impl std::fmt::Debug for Listing {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Listing").finish_non_exhaustive()
    }
}
