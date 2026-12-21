use std::collections::HashMap;
use std::fmt::Display;
use std::future::Future;
use std::sync::Arc;

use rikka_tool::{Function, Reply, Tool, Value};

/// Wraps a declared tool as a [`Function`]: `reading` parses the call's input into
/// a request, then `handle` runs it on `host`. A parse failure answers the call
/// without reaching the host.
pub fn function<H, I, R, E, Fut>(
    tool: Tool,
    reading: impl Fn(Value) -> Result<I, E> + Send + Sync + 'static,
    host: Arc<H>,
    handle: fn(&H, I) -> Fut,
) -> Function
where
    H: ?Sized + Send + Sync + 'static,
    I: Send + 'static,
    R: Into<Reply> + Send + 'static,
    E: Display + Send + 'static,
    Fut: Future<Output = Result<R, E>> + Send + 'static,
{
    Function::new(tool, move |input: Value| {
        let request = reading(input);
        let host = Arc::clone(&host);
        async move { handle(&host, request?).await }
    })
}

/// Finds the tool of `tools` whose `stem` is `name`, or says which tools `app` has.
pub fn tool_named<T: Copy>(
    app: &str,
    tools: &[T],
    stem: fn(T) -> &'static str,
    name: &str,
) -> Result<T, String> {
    tools
        .iter()
        .copied()
        .find(|tool| stem(*tool) == name)
        .ok_or_else(|| {
            let stems: Vec<&str> = tools.iter().map(|tool| stem(*tool)).collect();
            format!(
                "{app} has no tool \"{name}\"; its tools are {}",
                stems.join(", ")
            )
        })
}

/// Names the items of a document for tool calls: the first of equal names keeps
/// it, later ones become `name (2)`, `name (3)` and on.
#[must_use]
pub fn handles(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    names
        .into_iter()
        .map(|name| {
            let count = seen.entry(name.clone()).or_default();
            *count += 1;
            match *count {
                1 => name,
                number => format!("{name} ({number})"),
            }
        })
        .collect()
}
