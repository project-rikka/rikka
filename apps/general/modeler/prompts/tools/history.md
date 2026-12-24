+++
name = "History"

[params]
action = "`list` the entries, `undo`, `redo`, `revisit` one by `index`, `compare` two, `take-back` only what entry `index` changed, or `restore` a `part` as entry `index` had it."
steps = "Entries to undo or redo; 1 when omitted."
index = "An entry as `list` numbers them; for `compare`, the older one, the previous when omitted."
to = "For `compare`, the newer entry; the current one when omitted."
part = "For `restore`: outfit/part."
+++

Every edit is kept on disk with the model, also after closing it, and the list tells which ones the person made. An edit after an undo starts another line from there; the undone entries stay and can be revisited.

To take back something older while keeping what came after, use `take-back` or `restore` instead of undoing everything. Leave the person's entries alone unless they ask.
