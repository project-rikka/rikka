use std::sync::{Arc, Weak};

use rikka_assist::{Guide, Kit, KitTool, Params, Prepared, Result};
use rikka_assist_steps::kind::{choice, flag, integer, rect, text};
use rikka_assist_steps::{Parsed, schema as steps_schema};
use rikka_tool::{Reply, Tool, ToolKit, Value};
use tokio::task::JoinHandle;

use crate::browser::Inner;
use crate::order::{self, AFTERS, Order, STEPS};

const SYSTEM: &str = include_str!("../../../prompts/browser/system.md");

static TOOLS: [KitTool; 5] = rikka_assist::kit_tools! {
    "../../../prompts/browser";
    "open": Additive ["url"];
    "look": ReadOnly ["show"];
    "act": Destructive ["steps[].op"];
    "run": Destructive [];
    "tabs": Additive [];
};

static GUIDES: [Guide; 1] = rikka_assist::guides! {
    "../../../prompts/browser";
    "script": "the helpers of `Run`, with patterns for lists, tables, waiting, network and frames";
};

/// The tools of the agents' browser.
pub static KIT: Kit = Kit::new("Browser")
    .about("A web browser of your own: open sites, read them, click, type, fill forms, stay signed in, download, and run scripts over DevTools.")
    .instructions(SYSTEM)
    .tools(&TOOLS)
    .guides(&GUIDES)
    .declarations(declarations);

#[derive(Clone, Copy)]
enum Named {
    Open,
    Look,
    Act,
    Run,
    Tabs,
}

const ALL: [Named; 5] = [
    Named::Open,
    Named::Look,
    Named::Act,
    Named::Run,
    Named::Tabs,
];

impl Named {
    fn name(self) -> &'static str {
        match self {
            Named::Open => "Open",
            Named::Look => "Look",
            Named::Act => "Act",
            Named::Run => "Run",
            Named::Tabs => "Tabs",
        }
    }
}

/// Reads one call of the tool whose own name is `tool`.
pub fn order(tool: &str, input: Value) -> std::result::Result<Order, String> {
    let known = rikka_assist::tool_named(KIT.name(), &ALL, Named::name, tool)?;
    reading(known)(input)
}

fn reading(tool: Named) -> fn(Value) -> Parsed<Order> {
    match tool {
        Named::Open => order::open,
        Named::Look => order::look_order,
        Named::Act => order::act,
        Named::Run => order::run,
        Named::Tabs => order::tabs,
    }
}

fn declarations(prepared: &Prepared) -> Result<Vec<Tool>> {
    prepared.declare(&ALL, |tool| match tool {
        Named::Open => Params::new()
            .needed("url", text())
            .optional("new_tab", flag()),
        Named::Look => Params::new()
            .optional("show", choice(["elements", "text", "picture"]))
            .optional("within", text())
            .optional("from", integer())
            .optional("region", rect())
            .optional("tab", integer()),
        Named::Act => Params::new()
            .needed("steps", steps_schema(STEPS))
            .optional("then", choice(AFTERS.map(|(name, _)| name)))
            .optional("tab", integer()),
        Named::Run => Params::new()
            .needed("script", text())
            .optional("seconds", integer())
            .optional("tab", integer()),
        Named::Tabs => Params::new()
            .optional("select", integer())
            .optional("close", integer()),
    })
}

struct Host(Weak<Inner>);

struct Serving(JoinHandle<std::result::Result<Reply, String>>);

impl Drop for Serving {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Host {
    async fn serve(
        browser: Option<Arc<Inner>>,
        order: Order,
    ) -> std::result::Result<Reply, String> {
        let gone = || "the browser has closed".to_owned();
        let browser = browser.ok_or_else(gone)?;
        let engine = browser.engine.clone();
        let mut serving = Serving(engine.spawn(browser.serve(order)).ok_or_else(gone)?);
        (&mut serving.0).await.map_err(|error| error.to_string())?
    }
}

pub(crate) fn toolkit(browser: &Arc<Inner>) -> Result<ToolKit> {
    let host = Arc::new(Host(Arc::downgrade(browser)));
    let functions = KIT
        .declared()?
        .into_iter()
        .zip(ALL)
        .map(|(declared, tool)| {
            rikka_assist::function(
                declared,
                reading(tool),
                Arc::clone(&host),
                |host, order, _| Host::serve(host.0.upgrade(), order),
            )
        })
        .collect();
    KIT.toolkit(functions)
}
