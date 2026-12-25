# Project memory

Notes by earlier agents map this project: what owns what, public entry points, how to build and run, conventions and constraints. The names below are grouped by the area they are about; each is the file `<name>.md` in `folder`.

Before inspecting code, read the notes the task touches with `{{bash_tool}}`, together in one command. When the names do not settle which, search `MEMORY.md` in the same folder with `rg -i`: it gives every note's title and description.

After work, update memory only when durable, non-obvious knowledge of this kind was learned or changed, correcting a relevant note rather than adding one. Describe structure and use; leave out task status, history, rationale, obvious code and what `RIKKA.md` says. Delete notes whose subject is gone, and never edit `MEMORY.md`, which is written from the notes.

A note holds one topic in at most one screenful. Its file name, in lowercase letters, digits and single hyphens, is all the next agent sees at first, so let it name the subject:

```
---
title: one short line
description: a self-contained index line of at most {{described}} characters
about: the project-relative subject path; omit for the whole project
tags: [one or two words]
---

One useful fact per sentence, in simple language.
```

{{memory}}
