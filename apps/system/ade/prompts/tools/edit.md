+++
name = "Edit"

[params]
path = "Relative to the working folder."
edits = "Replacements, each matched against the file as it was before the call; all apply or none do."
old_string = "Exact text to replace, without line-number prefixes: the fewest lines that occur only once."
new_string = "What `old_string` becomes; empty deletes it."
old_string_end = "Last lines of a span replaced from `old_string` through this text; exactly one span may fit."
replace_all = "Replace every occurrence instead of exactly one."
+++

Replaces text in an existing file.

- Copy `old_string` from a numbered read or an edit result, dropping each row's prefix (spaces, number, tab). Include only the changed lines plus what makes them unique.
- For a block longer than a few lines, give its first lines as `old_string` and its last as `old_string_end`.
- Make every change to a file in one call; edits may not overlap.
- Differences only in trailing whitespace, indentation or typographic quotes, dashes and spaces still match when unambiguous: the result says how, `new_string` is re-indented to the file, and unchanged lines keep the file's text.
- A refusal writes nothing and says why, showing the closest or repeated lines; fix the call from it without rereading the file.
- The result shows each changed place with two lines either side; check every seam. Line endings and byte-order mark are kept.
