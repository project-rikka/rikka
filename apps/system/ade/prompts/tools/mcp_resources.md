+++
name = "McpResources"

[limits]
listed = 100
read_chars = 100000

[params]
action = "`list` resources and resource templates, or `read` one resource."
server = "Server name; `list` without it covers every server, `read` needs it."
uri = "For `read`: a URI from `list` or a tool reply, or a resource template with its placeholders filled in."
+++

Lists and reads the data MCP servers offer by URI.

- `list` shows at most {{listed}} resources per server with URI, name, type and description, plus templates: URIs with `{placeholders}` to fill in.
- `read` returns text, cut at {{read_chars}} characters, and shows pictures; other binary data is only described.
