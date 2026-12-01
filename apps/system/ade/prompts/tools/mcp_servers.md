+++
name = "McpServers"

[limits]
listed_tools = 24

[params]
action = "`list` shows every server; `add` adds or replaces one; `remove`, `enable` and `disable` change one; `sign_in` and `sign_out` handle a remote server's account; `reconnect` restarts one."
name = "Short lowercase name of letters, digits, `-` or `_`, such as `github`; every action except `list` needs it."
scope = "Where the server is kept: {{scope_names}}. `add` needs it when there is more than one."
command = "Local servers only: the shell-quoted command line, such as `npx -y @modelcontextprotocol/server-filesystem ~/Documents`."
cwd = "Local servers only: the folder it starts in."
env = "Local servers only: environment variables by name."
url = "Remote servers only: the Streamable HTTP endpoint, such as `https://mcp.example.com/mcp`."
headers = "Remote servers only: HTTP headers sent with every request, by name."
oauth = "Remote servers only, when the service's documentation requires it: a registered OAuth app's `client_id`, optional `client_secret` and its registered `callback_port`."
+++

Adds, changes and removes MCP servers and signs in to remote ones. Servers are kept in:

{{scopes}}

- Take the package, image or URL from the server's own documentation, preferring the service's official server; never guess one. Local servers usually start with `npx -y <package>`, `uvx <package>` or `docker run -i --rm <image>`.
- Before `add`, `remove` or `enable`, say in one sentence what the server is and why.
- Put a secret in a server only when the person gave it to you for that. Name one kept in the environment as `${NAME}` or `${NAME:-fallback}` in any field; it is filled in when the server starts. Otherwise add the server without it and ask the person to type the key into the server's entry in the MCP settings, keeping it out of this conversation.
- Services with accounts usually sign in with OAuth and need no keys. When a reply says a server needs sign-in, tell the person, then call `sign_in`: it opens their browser and waits until they finish.
- `list` hides variable and header values.
