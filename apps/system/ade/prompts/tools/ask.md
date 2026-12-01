+++
name = "AskUserQuestion"

[params]
questions = "All questions, in order."
question = "The full question."
header = "Two- or three-word topic label."
multi_select = "Allow several options; false by default."
options = "At least two distinct choices."
label = "Short name, returned as the answer."
description = "What the choice means, in one sentence."
+++

Asks the person and waits for the answers. Use it only when a needed choice depends on their intent and cannot be found out.

- Ask everything in one call. A free-text field is always added; never offer "Other".
