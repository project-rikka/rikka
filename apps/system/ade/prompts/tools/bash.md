+++
name = "Bash"

[limits]
timeout_ms = 120000
max_timeout_ms = 600000
output_bytes = 30000
retain_bytes = 200000
kept_logs = 200

[params]
command = "The command to run."
timeout = "Foreground wait in milliseconds: {{timeout_ms}} by default, at most {{max_timeout_ms}}."
background = "Return a job ID at once."
+++

Runs `bash -lc` in the working folder: a fresh shell per call, stdin closed, pagers off, stdout and stderr interleaved. Graphical programs open on this conversation's own screen, never on the person's desktop; the first one to connect starts that machine, which runs until `{{computer_tool}}` closes it. In a folder with a `flake.nix`, commands run inside its default dev shell, evaluated once (counting toward `timeout`) and again whenever its tracked `.nix` files or `flake.lock` change, so never wrap them in `nix develop`.

- Build and test commands (cargo, bazel, make, npm, pytest, go, nix, docker and the like) reply only with status and a log path under `.rikka/tmp`; read what you need from the log, such as `rg -n "^error" <log>`. Run them plainly: no pipes, filters, redirections or timeout wrappers.
- Other commands reply with up to {{output_bytes}} bytes, and the whole output in a log past that. The newest {{kept_logs}} logs are kept.
- A command still running at `timeout`, or started with `background`, becomes a `{{job_tool}}` job whose completion is announced; never wait with `sleep` or polling. Use `background`, never `&`, for servers and watchers.
- Search with `rg`, not `grep`. Read everything the next step needs in one call. Read files you may change with line numbers (`cat -n`; for large files, `cat -n <file> | sed -n '<first>,<last>p'` over whole functions around `rg -n` hits), and files you only study without.
- Change files only with `{{edit_tool}}` and `{{write_tool}}`, never `sed -i`, `awk`, `perl`, heredocs or redirection; the one exception is a broad mechanical change by a focused script, whose diff you then review.
