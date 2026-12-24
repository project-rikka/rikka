+++
name = "servers"
+++

# MCP servers

MCP servers give you tools from outside. Each connected one is a kit in `{{tool_search_tool}}`: `select:<server>` loads its tools and instructions. Those marked *resources* also offer data by URI through `{{resources_tool}}`. The person runs a server's prompts as `/<server>:<prompt>` and attaches its resources as `@<server>:<uri>`; what they bring arrives in their message. To add, change, remove or sign in to a server, use `{{mcp_tool}}`. Load both tools through `{{tool_search_tool}}`.

{{servers}}
