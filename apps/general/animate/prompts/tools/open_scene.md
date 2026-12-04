+++
name = "OpenScene"

[params]
path = "Absolute path of the .ranimate file to open."
discard = "Open even though the current scene has unsaved changes, losing them."
+++

Opens a .ranimate scene in place of the current one and answers with the new scene, as `{{scene_tool}}` describes it. Undo history starts over.

- With unsaved changes it refuses unless `discard` is true; ask the person, or call `{{save_scene_tool}}` first.
- When files the scene names are missing, the person is asked to find them before it opens.
