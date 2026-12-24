use launcher_sums::{Sums, is_sum};
use rikka_ui::{MaterialSymbol, tr};

use crate::provider::{Activation, CERTAIN, Hit, ProviderInfo, Query, QueryToken, RemoteSearch};

pub(crate) const ID: &str = "calc";

const TRIGGER: &str = "=";

#[derive(Debug, Default)]
pub(super) struct CalcProvider {
    sums: Sums,
}

impl RemoteSearch for CalcProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo::new(ID, tr!("shell.launcher.provider.calculator"))
            .icon(MaterialSymbol::CALCULATE)
            .trigger(TRIGGER)
            .without_history()
    }

    fn search(&mut self, query: &Query, token: &QueryToken) -> Vec<Hit> {
        let expression = query.text();
        if expression.is_empty() || !(query.is_forced() || is_sum(expression)) {
            return Vec::new();
        }
        let Some(result) = self.sums.answer(expression, || token.is_stale()) else {
            return Vec::new();
        };
        vec![
            Hit::new(result.clone(), result)
                .subtitle(expression)
                .echo()
                .score(CERTAIN),
        ]
    }

    fn taken(hit: &Hit) -> Activation {
        Activation::Copy(hit.id().to_owned())
    }
}
