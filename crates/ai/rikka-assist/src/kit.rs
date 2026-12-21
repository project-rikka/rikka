use std::sync::OnceLock;

use rikka_prompt::{Facts, Prompt};
use rikka_tool::{Function, Tool, ToolBuilder};

use crate::catalog::exposed;
use crate::effect::Effect;
use crate::error::{Error, Result};
use crate::offering::Offering;
use crate::relay::Relay;
use crate::serving::ToolRegistration;

const RELAY_LOG: &str = "warn";

type FactsOf = fn(&mut Facts) -> rikka_prompt::Result<()>;

type DeclarationsOf = fn(&Prepared) -> Result<Vec<Tool>>;

#[derive(Clone, Copy, Debug)]
pub struct KitTool {
    pub stem: &'static str,
    pub document: &'static str,
    pub gist: &'static [&'static str],
    pub effect: Effect,
}

pub struct Kit {
    name: &'static str,
    about: &'static str,
    system: &'static str,
    tools: &'static [KitTool],
    facts: FactsOf,
    declarations: DeclarationsOf,
    prepared: OnceLock<std::result::Result<Prepared, String>>,
}

#[derive(Debug)]
pub struct Prepared {
    tools: Vec<Prompt>,
    facts: Facts,
    instructions: String,
}

impl Kit {
    #[must_use]
    pub const fn new(name: &'static str) -> Kit {
        Kit {
            name,
            about: "",
            system: "",
            tools: &[],
            facts: no_facts,
            declarations: undeclared,
            prepared: OnceLock::new(),
        }
    }

    #[must_use]
    pub const fn about(mut self, about: &'static str) -> Kit {
        self.about = about;
        self
    }

    #[must_use]
    pub const fn instructions(mut self, system: &'static str) -> Kit {
        self.system = system;
        self
    }

    #[must_use]
    pub const fn tools(mut self, tools: &'static [KitTool]) -> Kit {
        self.tools = tools;
        self
    }

    #[must_use]
    pub const fn facts(mut self, facts: FactsOf) -> Kit {
        self.facts = facts;
        self
    }

    #[must_use]
    pub const fn declarations(mut self, declarations: DeclarationsOf) -> Kit {
        self.declarations = declarations;
        self
    }

    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn prepared(&self) -> Result<&Prepared> {
        self.prepared
            .get_or_init(|| self.prepare().map_err(|error| error.to_string()))
            .as_ref()
            .map_err(|error| Error::Unprepared(error.clone()))
    }

    pub fn offering(&self, title: impl Into<String>) -> Result<Offering> {
        let prepared = self.prepared()?;
        let offering = Offering::new(self.name)?
            .with_title(title)
            .with_description(self.about)
            .with_instructions(prepared.instructions.as_str());
        Ok(self
            .tools
            .iter()
            .zip(&prepared.tools)
            .fold(offering, |offering, (tool, prompt)| {
                offering
                    .gist(prompt.name(), tool.gist.iter().copied())
                    .effect(prompt.name(), tool.effect)
            }))
    }

    pub fn declared(&self) -> Result<Vec<Tool>> {
        (self.declarations)(self.prepared()?)
    }

    /// Offers one window's tools under the app's `title`; a failure is logged and
    /// leaves the window without tools.
    pub fn seat(
        &self,
        title: impl Into<String>,
        window: impl Into<String>,
        functions: Result<Vec<Function>>,
    ) -> Option<ToolRegistration> {
        self.offering(title)
            .and_then(|offering| ToolRegistration::register(offering, window, functions?))
            .inspect_err(
                |error| tracing::warn!(%error, kit = self.name, "failed to offer window tools"),
            )
            .ok()
    }

    pub fn relay(&self, title: impl Into<String>) -> Result<()> {
        rikka_log::install(RELAY_LOG);
        Relay::new(self.offering(title)?, self.declared()?)?.serve_stdio()
    }

    fn prepare(&self) -> rikka_prompt::Result<Prepared> {
        let tools = self
            .tools
            .iter()
            .map(|tool| Prompt::read(tool.stem, tool.document))
            .collect::<rikka_prompt::Result<Vec<Prompt>>>()?;
        let mut facts = Facts::new();
        for (tool, prompt) in self.tools.iter().zip(&tools) {
            facts.set(
                format!("{}_tool", tool.stem),
                exposed(self.name, prompt.name()),
            );
        }
        (self.facts)(&mut facts)?;
        let instructions = Prompt::read("system", self.system)?.body(&facts)?;
        Ok(Prepared {
            tools,
            facts,
            instructions,
        })
    }
}

impl std::fmt::Debug for Kit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Kit")
            .field("name", &self.name)
            .field("tools", &self.tools.len())
            .finish_non_exhaustive()
    }
}

impl Prepared {
    /// Declares `tools` in kit order: each starts from its prompt's name and body,
    /// `describe` adds its parameters, and the result is checked.
    pub fn declarations<T: Copy>(
        &self,
        tools: &[T],
        describe: impl Fn(T, &Prompt, ToolBuilder) -> Result<ToolBuilder>,
    ) -> Result<Vec<Tool>> {
        tools
            .iter()
            .enumerate()
            .map(|(index, &tool)| {
                let prompt = self.tool(index);
                let declared = Tool::new(prompt.name()).description(prompt.body(&self.facts)?);
                describe(tool, prompt, declared)?
                    .build()
                    .map_err(|source| Error::Declaration {
                        name: prompt.name().to_owned(),
                        source,
                    })
            })
            .collect()
    }

    #[must_use]
    pub fn tool(&self, index: usize) -> &Prompt {
        &self.tools[index]
    }

    #[must_use]
    pub fn facts(&self) -> &Facts {
        &self.facts
    }
}

fn no_facts(_: &mut Facts) -> rikka_prompt::Result<()> {
    Ok(())
}

fn undeclared(_: &Prepared) -> Result<Vec<Tool>> {
    Ok(Vec::new())
}
