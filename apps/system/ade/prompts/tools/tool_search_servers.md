+++
name = "ToolSearch"

[limits]
results = 5

[params]
query = "Use `select:Name` or `select:One,Two` for exact tools, and `select:<server>` for every tool of a connected MCP server. Otherwise search names and descriptions by words; prefix required words with `+`."
max_results = "Maximum word-search results; {{results}} by default."
+++

Loads the declarations of deferred tools, listed in your instructions, so they can be called for the rest of the conversation.

Each connected MCP server is one kit under its name. Its instructions arrive in an `<instructions>` block when its first tool loads.
