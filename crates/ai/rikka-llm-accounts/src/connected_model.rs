use rikka_llm::{Effort, Model, ModelInfo};

use crate::account_id::AccountId;
use crate::error::Result;
use crate::roster::ModelRoster;

#[derive(Clone, Debug)]
pub struct ConnectedModel {
    roster: ModelRoster,
    account: Option<AccountId>,
    model: Model,
    info: Option<ModelInfo>,
    effort: Option<Effort>,
}

impl ConnectedModel {
    #[must_use]
    pub fn new(model: Model, info: Option<ModelInfo>, effort: Effort) -> ConnectedModel {
        ConnectedModel::assemble(ModelRoster::none(), None, model, info, effort)
    }

    pub(crate) fn from_roster(
        roster: ModelRoster,
        account: AccountId,
        model: Model,
        info: Option<ModelInfo>,
        requested_effort: Effort,
    ) -> ConnectedModel {
        ConnectedModel::assemble(roster, Some(account), model, info, requested_effort)
    }

    fn assemble(
        roster: ModelRoster,
        account: Option<AccountId>,
        model: Model,
        info: Option<ModelInfo>,
        requested_effort: Effort,
    ) -> ConnectedModel {
        let effort = info
            .as_ref()
            .and_then(|info| info.nearest_effort(requested_effort));
        ConnectedModel {
            roster,
            account,
            model,
            info,
            effort,
        }
    }

    #[must_use]
    pub fn model(&self) -> &Model {
        &self.model
    }

    #[must_use]
    pub fn account(&self) -> Option<AccountId> {
        self.account
    }

    #[must_use]
    pub fn account_label(&self) -> Option<&str> {
        self.account.and_then(|id| self.roster.label_of(id))
    }

    #[must_use]
    pub fn name(&self) -> &str {
        self.info
            .as_ref()
            .map_or_else(|| self.model.name(), ModelInfo::name)
    }

    #[must_use]
    pub fn info(&self) -> Option<&ModelInfo> {
        self.info.as_ref()
    }

    #[must_use]
    pub fn context_window(&self) -> u64 {
        self.info.as_ref().map_or(0, ModelInfo::context)
    }

    #[must_use]
    pub fn max_output(&self) -> u64 {
        self.info
            .as_ref()
            .map_or(0, |info| u64::from(info.output()))
    }

    #[must_use]
    pub fn effort(&self) -> Option<Effort> {
        self.effort
    }

    #[must_use]
    pub fn roster(&self) -> &ModelRoster {
        &self.roster
    }

    pub fn connect_named(&self, named: &str, effort: Option<Effort>) -> Result<ConnectedModel> {
        self.roster
            .connect_named(named, effort.or(self.effort), self.account.as_slice())
    }

    #[must_use]
    pub fn with_effort(&self, effort: Effort) -> ConnectedModel {
        ConnectedModel::assemble(
            self.roster.clone(),
            self.account,
            self.model.clone(),
            self.info.clone(),
            effort,
        )
    }

    #[must_use]
    pub fn label(&self) -> String {
        match self.effort.and_then(Effort::name) {
            Some(effort) => format!("{} ({effort})", self.name()),
            None => self.name().to_owned(),
        }
    }
}
