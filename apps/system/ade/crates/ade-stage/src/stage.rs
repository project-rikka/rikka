use std::any::Any;
use std::sync::Arc;

use ade_browser::Browser;
use ade_computer::Computer;
use ade_tools::{Entry, Machine};
use rikka_embed::{Embed, EmbedBuilder};
use rikka_prompt::{Facts, Prompt};
use rikka_tool::{Function, ToolKitSet};

use crate::hosted::HostedApps;
use crate::installed::Installed;

/// Makes the screens the agent's apps open on.
#[derive(Clone)]
pub struct Embedding(Arc<dyn Fn() -> EmbedBuilder + Send + Sync>);

impl Embedding {
    pub fn new(describe: impl Fn() -> EmbedBuilder + Send + Sync + 'static) -> Embedding {
        Embedding(Arc::new(describe))
    }

    pub(crate) fn start(&self) -> rikka_embed::Result<Embed> {
        (self.0)().start()
    }
}

impl std::fmt::Debug for Embedding {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Embedding").finish_non_exhaustive()
    }
}

/// Everything one conversation's agent works on by itself: its computer, browser and apps.
#[derive(Clone, Debug)]
pub struct Stage {
    computer: Computer,
    browser: Browser,
    apps: HostedApps,
}

impl Stage {
    #[must_use]
    pub fn new(browser: Browser, installed: Installed, embedding: Embedding) -> Stage {
        Stage {
            computer: Computer::new(),
            browser,
            apps: HostedApps::new(installed, embedding),
        }
    }

    #[must_use]
    pub fn of(machine: &dyn Machine) -> Option<&Stage> {
        let machine: &dyn Any = machine;
        machine.downcast_ref::<Stage>()
    }

    #[must_use]
    pub fn computer(&self) -> &Computer {
        &self.computer
    }

    #[must_use]
    pub fn browser(&self) -> &Browser {
        &self.browser
    }

    #[must_use]
    pub fn apps(&self) -> &HostedApps {
        &self.apps
    }

    #[must_use]
    pub fn is_open(&self) -> bool {
        self.computer.status().is_open()
            || !self.browser.tabs().is_empty()
            || !self.apps.opened().is_empty()
    }
}

impl Machine for Stage {
    fn tool(&self, prompt: &Prompt, facts: &Facts) -> ade_tools::Result<Function> {
        self.computer.tool(prompt, facts)
    }

    fn toolkit_sets(&self) -> Vec<ToolKitSet> {
        vec![self.browser.shelf().clone(), self.apps.shelf().clone()]
    }

    fn isolated(&self) -> Arc<dyn Machine> {
        Arc::new(Stage {
            computer: Computer::new(),
            browser: self.browser.isolated(),
            apps: self.apps.isolated(),
        })
    }

    fn enter(&self) -> Box<dyn Entry> {
        self.computer.enter()
    }
}
