use std::path::PathBuf;
use std::sync::Arc;

use rikka_agent::{Deferred, Function, ToolKitRegistry, ToolKitSet};
use rikka_file_edit::History;

use crate::askpass::Askpass;
use crate::error::Result;
use crate::file_history::FileHistory;
use crate::jobs::Jobs;
use crate::machine::Machine;
use crate::questions::Questions;
use crate::secrets::Secrets;
use crate::toolbox_base::{Owned, ToolboxBase};
use crate::toolbox_builder::ToolboxBuilder;

#[derive(Debug)]
pub struct Toolbox {
    functions: Vec<Function>,
    deferred: Deferred,
    searchable: Option<String>,
    toolkits: Option<ToolKitRegistry>,
    connected: Option<ToolKitSet>,
    machine: Option<Arc<dyn Machine>>,
    questions: Option<Questions>,
    secrets: Secrets,
    askpass: Option<Askpass>,
    jobs: Jobs,
    history: FileHistory,
    base: Arc<ToolboxBase>,
}

impl Toolbox {
    #[must_use]
    pub fn builder(root: impl Into<PathBuf>) -> ToolboxBuilder {
        ToolboxBuilder::new(root)
    }

    pub(crate) fn from_builder(builder: ToolboxBuilder) -> Result<Toolbox> {
        let base = Arc::new(ToolboxBase::new(&builder)?);
        let owned = Owned::asking(&base, builder.machine, None);
        Toolbox::new(base, owned)
    }

    pub fn fresh(&self, connected: ToolKitSet) -> Result<Toolbox> {
        let machine = self.machine.as_ref().map(|machine| machine.isolated());
        let owned = Owned::asking(&self.base, machine, Some(connected));
        Toolbox::new(Arc::clone(&self.base), owned)
    }

    pub fn refit(&self, connected: ToolKitSet, previous: &Toolbox) -> Result<Toolbox> {
        Toolbox::new(
            Arc::clone(&self.base),
            Owned {
                questions: previous.questions.clone(),
                machine: previous.machine.clone(),
                secrets: previous.secrets.clone(),
                askpass: previous.askpass.clone(),
                history: FileHistory::default(),
                connected: Some(connected),
            },
        )
    }

    pub fn for_subagent(&self) -> Result<Toolbox> {
        Toolbox::new(
            Arc::clone(&self.base),
            Owned {
                questions: None,
                machine: self.machine.clone(),
                secrets: self.secrets.clone(),
                askpass: self.askpass.clone(),
                history: self.history.clone(),
                connected: None,
            },
        )
    }

    pub fn keep_files_in(&self, history: History) {
        self.history.keep_in(history);
    }

    #[must_use]
    pub fn history(&self) -> Option<History> {
        self.history.history()
    }

    #[must_use]
    pub fn functions(&self) -> &[Function] {
        &self.functions
    }

    #[must_use]
    pub fn deferred(&self) -> &Deferred {
        &self.deferred
    }

    #[must_use]
    pub fn searchable(&self) -> Option<&str> {
        self.searchable.as_deref()
    }

    #[must_use]
    pub fn toolkits(&self) -> Option<&ToolKitRegistry> {
        self.toolkits.as_ref()
    }

    #[must_use]
    pub fn connected(&self) -> Option<&ToolKitSet> {
        self.connected.as_ref()
    }

    #[must_use]
    pub fn questions(&self) -> Option<&Questions> {
        self.questions.as_ref()
    }

    #[must_use]
    pub fn machine(&self) -> Option<&dyn Machine> {
        self.machine.as_deref()
    }

    #[must_use]
    pub fn jobs(&self) -> &Jobs {
        &self.jobs
    }

    fn new(base: Arc<ToolboxBase>, owned: Owned) -> Result<Toolbox> {
        let history = owned.history.clone();
        let connected = owned.connected.clone();
        let secrets = owned.secrets.clone();
        let askpass = owned.askpass.clone();
        let parts = base.instantiate(owned)?;
        Ok(Toolbox {
            functions: parts.functions,
            deferred: parts.deferred,
            searchable: parts.searchable,
            toolkits: parts.toolkits,
            connected,
            machine: parts.machine,
            questions: parts.questions,
            secrets,
            askpass,
            jobs: parts.jobs,
            history,
            base,
        })
    }
}
