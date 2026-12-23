use std::sync::OnceLock;

use rikka_prompt::{Facts, Prompt};
use rikka_tool::{Function, Tool, ToolKit};

use crate::catalog::exposed;
use crate::effect::Effect;
use crate::error::{Error, Result};
use crate::guide::{Chapter, GUIDE, Guide, Handbook};
use crate::manifest::{Manifest, describing};
use crate::offering::Offering;
use crate::params::Params;
use crate::relay::Relay;
use crate::serving::ToolRegistration;

const RELAY_LOG: &str = "warn";

const MOST_SHOWN: usize = 2048;

type FactsOf = fn(&mut Facts) -> rikka_prompt::Result<()>;

type DeclarationsOf = fn(&Prepared) -> Result<Vec<Tool>>;

#[derive(Clone, Copy, Debug)]
pub struct KitTool {
    pub stem: &'static str,
    pub document: &'static str,
    pub gist: &'static [&'static str],
    pub effect: Effect,
}

/// The tools of a kit whose prompts lie in `<folder>/tools/<stem>.md`, beside the caller.
#[macro_export]
macro_rules! kit_tools {
    ($folder:literal; $($stem:literal: $effect:ident [$($gist:literal),*];)+) => {
        [$($crate::KitTool {
            stem: $stem,
            effect: $crate::Effect::$effect,
            document: include_str!(concat!($folder, "/tools/", $stem, ".md")),
            gist: &[$($gist),*],
        }),+]
    };
}

/// The guides of a kit whose documents lie in `<folder>/guides/<topic>.md`, beside the caller.
#[macro_export]
macro_rules! guides {
    ($folder:literal; $($topic:literal: $about:literal;)+) => {
        [$($crate::Guide {
            topic: $topic,
            about: $about,
            document: include_str!(concat!($folder, "/guides/", $topic, ".md")),
        }),+]
    };
}

pub struct Kit {
    name: &'static str,
    about: &'static str,
    system: &'static str,
    tools: &'static [KitTool],
    guides: &'static [Guide],
    facts: FactsOf,
    declarations: DeclarationsOf,
    prepared: OnceLock<std::result::Result<Prepared, String>>,
}

#[derive(Debug)]
pub struct Prepared {
    tools: Vec<Prompt>,
    facts: Facts,
    instructions: String,
    chapters: Vec<Chapter>,
}

impl Kit {
    #[must_use]
    pub const fn new(name: &'static str) -> Kit {
        Kit {
            name,
            about: "",
            system: "",
            tools: &[],
            guides: &[],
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

    /// Reference documents the kit's `Guide` tool answers by topic.
    #[must_use]
    pub const fn guides(mut self, guides: &'static [Guide]) -> Kit {
        self.guides = guides;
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

    #[must_use]
    pub fn about_text(&self) -> &'static str {
        self.about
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
            .with_instructions(prepared.instructions.as_str())
            .guided(&prepared.chapters);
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

    /// The kit for a program that calls `functions` itself, under the names its prompts use.
    pub fn toolkit(&self, functions: Vec<Function>) -> Result<ToolKit> {
        let prepared = self.prepared()?;
        let mut named = Vec::with_capacity(functions.len() + 1);
        for function in functions {
            named.push(renamed(self.name, function)?);
        }
        let handbook = Handbook::new(&prepared.chapters);
        if !handbook.is_empty() {
            named.push(guide(self.name, handbook)?);
        }
        Ok(ToolKit::new(self.name)
            .with_description(self.about)
            .with_instructions(prepared.instructions.as_str())
            .with_functions(named))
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

    /// Serves a launch for which [`launched_for_tools`](crate::launched_for_tools) holds:
    /// prints the kit's [`Manifest`] or relays its tools over stdio.
    pub fn serve_launch(&self, title: impl Into<String>) -> Result<()> {
        let (offering, declared) = (self.offering(title)?, self.declared()?);
        if describing() {
            return Manifest::new(&offering, &declared).print();
        }
        rikka_log::install(RELAY_LOG);
        Relay::new(offering, declared)?.serve_stdio()
    }

    /// What [`Manifest::read`] learns from the kit's program.
    pub fn manifest(&self, title: impl Into<String>) -> Result<Manifest> {
        Ok(Manifest::new(&self.offering(title)?, &self.declared()?))
    }

    fn prepare(&self) -> Result<Prepared> {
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
        facts.set("guide_tool", exposed(self.name, GUIDE));
        (self.facts)(&mut facts)?;
        let instructions = Prompt::read("system", self.system)?.body(&facts)?;
        shown_whole("the instructions", &instructions)?;
        let chapters = self
            .guides
            .iter()
            .map(|guide| {
                Ok(Chapter {
                    topic: guide.topic.to_owned(),
                    about: guide.about.to_owned(),
                    text: Prompt::read(guide.topic, guide.document)?.body(&facts)?,
                })
            })
            .collect::<rikka_prompt::Result<Vec<Chapter>>>()?;
        Ok(Prepared {
            tools,
            facts,
            instructions,
            chapters,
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
    /// Declares `tools` in kit order: each takes its name and description from its
    /// prompt, which also describes every parameter `params` gives it.
    pub fn declare<T: Copy>(&self, tools: &[T], params: impl Fn(T) -> Params) -> Result<Vec<Tool>> {
        tools
            .iter()
            .zip(&self.tools)
            .map(|(&tool, prompt)| self.declared(prompt, params(tool)))
            .collect()
    }

    fn declared(&self, prompt: &Prompt, params: Params) -> Result<Tool> {
        let description = prompt.body(&self.facts)?;
        shown_whole(prompt.name(), &description)?;
        let mut declared = Tool::new(prompt.name()).description(description);
        for param in params.into_params() {
            let schema = param
                .schema
                .describe(prompt.param(param.name, &self.facts)?);
            declared = declared.param(param.name, schema);
            if !param.needed {
                declared = declared.optional(param.name);
            }
        }
        declared.build().map_err(|source| Error::Declaration {
            name: prompt.name().to_owned(),
            source,
        })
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

fn renamed(kit: &str, function: Function) -> Result<Function> {
    let tool = function.tool();
    let name = exposed(kit, tool.name());
    let declared = Tool::from_schema(&name, tool.schema().clone())
        .description(tool.description())
        .build()
        .map_err(|source| Error::Declaration { name, source })?;
    Ok(function.declared_as(declared))
}

fn guide(kit: &str, handbook: Handbook) -> Result<Function> {
    let name = exposed(kit, GUIDE);
    let declared = Tool::from_schema(&name, handbook.schema())
        .description(handbook.description())
        .build()
        .map_err(|source| Error::Declaration { name, source })?;
    Ok(handbook.into_function(declared))
}

fn shown_whole(what: &str, text: &str) -> Result<()> {
    match text.chars().count() {
        length if length > MOST_SHOWN => Err(Error::Overlong {
            what: what.to_owned(),
            length,
            most: MOST_SHOWN,
        }),
        _ => Ok(()),
    }
}

fn no_facts(_: &mut Facts) -> rikka_prompt::Result<()> {
    Ok(())
}

fn undeclared(_: &Prepared) -> Result<Vec<Tool>> {
    Ok(Vec::new())
}
