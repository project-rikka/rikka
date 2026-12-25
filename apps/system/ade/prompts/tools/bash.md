+++
name = "Bash"

[limits]
timeout_ms = 10000
max_timeout_ms = 30000
output_bytes = 30000
retain_bytes = 200000
kept_logs = 200

[params]
command = "The command to run."
timeout = "Foreground wait in milliseconds: {{timeout_ms}} by default, at most {{max_timeout_ms}}."
background = "Return a job ID at once."
+++

Runs `bash -lc` in the working folder: a fresh shell per call, stdin closed, pagers off, stdout and stderr interleaved. Graphical programs open on this conversation's own screen, never on the person's desktop; the first one to connect starts that machine, which runs until `{{computer_tool}}` closes it. In a folder with a `flake.nix`, commands run inside its default dev shell, evaluated once and again whenever its tracked `.nix` files or `flake.lock` change, so never wrap them in `nix develop`.

- Build and test commands (cargo, make, npm, pytest, nix, docker and the like) reply only with status and a log path under `.rikka/tmp`; read what you need from the log, such as `rg -n "^error" <log>`. Run them plainly: no pipes, filters, redirections or timeout wrappers.
- Other commands reply with up to {{output_bytes}} bytes, and the whole output in a log past that. The newest {{kept_logs}} logs are kept.
- A call waits up to `timeout`, dev shell evaluation included. A command still running or not yet started by then, or started with `background`, becomes a `{{job_tool}}` job whose end is announced, even after your turn has ended. Start builds and tests you expect to outlast the wait with `background`.
- While a job runs, do independent work, or end your turn with one line naming what you wait for: its notice resumes you. Never wait with `sleep` or polling. Use `background`, never `&`, for servers and watchers.
- Search with `rg`, not `grep`. Read what the next step needs in one call: short files whole, long ones by whole functions around `rg -n` hits. Number the lines of files you may change (`cat -n <file>`, or `cat -n <file> | sed -n '<first>,<last>p'`).
- Change files with `{{edit_tool}}` and `{{write_tool}}`, not through the shell, except for a broad mechanical change by a focused script whose diff you then review.
- `sudo` shows the person the command on a card and asks for their password, which goes to sudo alone; if they let ADE remember it, later `sudo` runs within five minutes go through unasked. Put everything that needs root into one command. Credentials come from `{{secret_tool}}`, never from the chat.
