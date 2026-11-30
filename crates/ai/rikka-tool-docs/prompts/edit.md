+++
name = "Edit"

[params]
path = "Relative to the working folder."
edits = "Changes to the file, each setting exactly one of `lines`, `after` or `before`; all apply or none do."
lines = "Anchor of the one line to replace, or anchors of the first and last line of a range."
after = "Anchor of the line the text goes after."
before = "Anchor of the line the text goes before."
text = "The new lines joined by `\\n`, without anchors; a trailing `\\n` adds an empty line. Empty `text` deletes a `lines` range, or inserts one empty line after or before."
+++

Changes lines of an existing file by their anchors; `{{write_tool}}` creates or replaces whole files.

- An anchor is a line number with its tag, like `12#ab`. Numbered rows of working-folder files in `{{bash_tool}}` output (`cat -n`, `rg -n`, `grep -n`) and every edit result print it before each line; copy number and tag together from one row. The tag is a hash of that line: never guess one or take it from a neighbouring row. A line you have not seen tagged, such as one read without numbers or in a file you just wrote, needs a numbered read first. Rows cut short or renumbered (`cut`, `sed -n … | cat -n`) carry no tag.
- `text` is exactly what the lines become or what goes in: leave out the kept lines beside it, including an `after` or `before` line, and write every blank line the result needs.
- Make every change to a file in one call. All its anchors refer to the file before the call, so edits never shift each other, but they may not overlap. After an edit, send anchors exactly as you were shown them, never with line numbers shifted by hand: anchors from an earlier listing are moved to where their lines went, and the result names the moves.
- A refusal writes nothing and shows the lines involved with current anchors: a stale or mistyped anchor, overlapping edits, a kept line repeated, or new syntax errors. Fix the call from it; do not reread the file.
- The result shows each changed place with two lines either side and fresh anchors; check every seam there. Line endings and byte-order mark are kept.
