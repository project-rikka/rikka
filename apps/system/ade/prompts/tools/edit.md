+++
name = "Edit"

[params]
path = "Relative to the working folder."
edits = "Replacements in this file, each matched against the file as it was before the call; all apply or none do."
old_string = "Text to replace, exactly as in the file and without line-number prefixes: the fewest lines that occur only once."
new_string = "What `old_string` becomes; empty deletes it."
old_string_end = "Makes a span: everything from `old_string` through the end of this text is replaced, so a long block needs only its first and last lines. Exactly one span may fit."
replace_all = "Replace every occurrence of `old_string` rather than exactly one."
+++

Replaces text in an existing file; `{{write_tool}}` creates or replaces whole files.

- Copy `old_string` from a numbered read in `{{bash_tool}}` or from an edit result, leaving out each row's prefix (spaces, number, tab). Keep both strings small: the lines that change plus only what makes `old_string` unique, never unchanged padding before or after.
- For a block longer than a few lines, give its first lines as `old_string` and its last lines as `old_string_end` instead of copying it whole.
- Make every change to a file in one call, as several `edits`. Each is matched against the file before the call, so they never shift each other, but they may not overlap. Edits to different files can go in parallel calls.
- Text that differs from the file only in trailing whitespace, indentation or typographic quotes, dashes and spaces still matches when it fits one place: the result names how, `new_string` is re-indented to the file, and lines left as they were keep the file's own text.
- A refusal writes nothing and says why: text not found (with the closest lines and the first line that differs), found more than once (with their lines), overlapping edits, copied line numbers, a line beside the change repeated, or new syntax errors. Fix the call from it; do not reread the file.
- The result shows each changed place with two lines either side; check every seam there. Line endings and byte-order mark are kept.
