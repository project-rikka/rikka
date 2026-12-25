use std::path::Path;
use std::sync::Arc;

use ade_browser::{Browser, Engine, KIT as BROWSER};
use ade_guide::Nearby;
use ade_mcp::Hub;
use ade_memory::DESCRIBED;
use ade_prompt::{AGENT, Facts, Prompt, Prompts, SKILL};
use ade_stage::{AgentApp, Embedding, Installed, Stage};
use ade_thread::Assistant;
use ade_tools::Toolbox;
use ade_web::Web;
use rikka_agent::{CompactionPrompts, Function, ToolKit};

use crate::project::catalogs::Catalogs;
use crate::setup::Setup;

const ASKPASS: &str = "rikka-ade-askpass";

#[derive(Debug, thiserror::Error)]
pub(crate) enum AssemblyError {
    #[error(transparent)]
    Prompts(#[from] ade_prompt::Error),

    #[error(transparent)]
    Document(#[from] rikka_prompt::Error),

    #[error(transparent)]
    Skills(#[from] ade_skill::Error),

    #[error(transparent)]
    Tools(#[from] ade_tools::Error),

    #[error(transparent)]
    Thread(#[from] ade_thread::Error),
}

#[derive(Clone, Debug)]
pub(crate) struct Assembly {
    pub(crate) hub: Hub,
    pub(crate) engine: Engine,
    pub(crate) installed: Installed,
    pub(crate) embedding: Embedding,
    pub(crate) web: Web,
    pub(crate) models: String,
    pub(crate) language: String,
}

impl Assembly {
    pub(crate) fn new(hub: Hub, setup: &Setup) -> Assembly {
        Assembly {
            hub,
            engine: setup.engine.clone(),
            installed: setup.installed.clone(),
            embedding: setup.embedding.clone(),
            web: setup.web.clone(),
            models: setup.llm.roster().summary(),
            language: setup.llm.reply_language().to_owned(),
        }
    }
}

pub(crate) fn assemble(
    root: &Path,
    assembly: &Assembly,
    catalogs: &Catalogs,
) -> Result<Assistant, AssemblyError> {
    let prompts = Prompts::load()?;
    let mut facts = prompts.facts(root, &assembly.language)?;
    facts.set("models", assembly.models.clone());
    let standing = standing(&prompts, &facts, catalogs, assembly)?;
    let skills = &catalogs.skills;

    let mut setup = assembly.hub.equip(
        Toolbox::builder(root)
            .granted(Catalogs::project_folders(root))
            .machine(Stage::new(
                Browser::new(assembly.engine.clone()),
                assembly.installed.clone(),
                assembly.embedding.clone(),
            ))
            .askpass(rikka_open::companion(ASKPASS))
            .web(assembly.web.clone())
            .path_instructions(Arc::new(Nearby::new(root))),
    );

    if !skills.is_empty() {
        setup = setup.tools([ade_skill::declare(skills, prompts.tool(SKILL)?, &facts)?]);
    }

    let mut briefing = standing.clone();
    briefing.push(prompts.subagent().body(&facts)?);

    let app = prompts.app().clone();
    let mut making = Assistant::builder(setup.build()?)
        .interjection_lead(prompts.interjected().body(&facts)?)
        .compaction_prompts(CompactionPrompts::new(prompts.compact().body(&facts)?))
        .connected_note(move |kit| connected_note(&app, kit))
        .subagents(briefing, prompts.tool(AGENT)?, &facts);

    for instruction in standing {
        making = making.instruction(instruction);
    }
    Ok(making.build()?)
}

fn connected_note(app: &Prompt, kit: &ToolKit) -> Option<String> {
    let tools: Vec<&str> = kit.functions().iter().map(Function::name).collect();
    let mut facts = Facts::new();
    facts.set("app", kit.name());
    facts.set("tools", tools.join(", "));
    facts.set("instructions", kit.instructions().trim());
    app.body(&facts)
        .map(|note| note.trim().to_owned())
        .inspect_err(|error| tracing::warn!("failed to render the {} note: {error}", kit.name()))
        .ok()
}

fn listed(apps: &[AgentApp]) -> String {
    let installed = apps
        .iter()
        .map(|app| (app.manifest().kit(), app.manifest().about()));
    std::iter::once((BROWSER.name(), BROWSER.about_text()))
        .chain(installed)
        .map(|(kit, about)| format!("- `{kit}`: {about}"))
        .collect::<Vec<String>>()
        .join("\n")
}

fn standing(
    prompts: &Prompts,
    facts: &Facts,
    catalogs: &Catalogs,
    assembly: &Assembly,
) -> Result<Vec<String>, AssemblyError> {
    let mut standing = vec![prompts.system().body(facts)?];

    if !catalogs.guides.is_empty() {
        let mut facts = facts.clone();
        facts.set("guides", catalogs.guides.render());
        standing.push(prompts.guides().body(&facts)?);
    }

    let memory = catalogs.memories.render();
    if !memory.is_empty() {
        let mut facts = facts.clone();
        facts.set("memory", memory);
        facts.set("described", DESCRIBED.to_string());
        standing.push(prompts.memory().body(&facts)?);
    }

    if !catalogs.skills.is_empty() {
        let mut facts = facts.clone();
        facts.set("skills", catalogs.skills.catalogue());
        standing.push(prompts.skills().body(&facts)?);
    }

    let mut stated = facts.clone();
    stated.set("apps", listed(&assembly.installed.apps()));
    standing.push(prompts.apps().body(&stated)?);

    standing.push(assembly.hub.instruction());
    standing.push(prompts.environment().body(facts)?);
    Ok(standing)
}
