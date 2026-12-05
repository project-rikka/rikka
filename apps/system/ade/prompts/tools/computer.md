+++
name = "Computer"
deferred = true

[limits]
idle_timeout_ms = 3000
window_timeout_ms = 10000
longest_seconds = 30
turns = 3
most_turns = 30
most_repeats = 100

[params]
actions = "Actions run in order, each an object with `action` and its fields."
action = "One of: `start`, `close`, `screenshot`, `zoom`, `windows`, `cursor_position`, `mouse_move`, `left_click`, `right_click`, `middle_click`, `double_click`, `triple_click`, `left_mouse_down`, `left_mouse_up`, `left_click_drag`, `scroll`, `key`, `hold_key`, `type`, `wait`, `launch`."
coordinate = "`[x, y]` in screenshot pixels. Required for `mouse_move` and `left_click_drag`; optional for clicks, `left_mouse_down`, `left_mouse_up` and `scroll`, which otherwise use the pointer."
start_coordinate = "`[x, y]` start of `left_click_drag`; the pointer by default."
region = "`[x0, y0, x1, y1]` for `zoom`, in screenshot pixels."
text = "Keys for `key` or `hold_key`; characters for `type`; command for `launch`; modifiers such as `ctrl+shift` for clicks, `left_click_drag` or `scroll`."
repeat = "Presses for `key`: 1 by default, at most {{most_repeats}}."
scroll_direction = "`up`, `down`, `left` or `right`."
scroll_amount = "Wheel turns: {{turns}} by default, at most {{most_turns}}."
duration = "Seconds for `wait` or `hold_key`; at most {{longest_seconds}}."
width = "Screen width for `start`; {{width}} by default."
height = "Screen height for `start`; {{height}} by default."
+++

Controls this conversation's own Rikka machine, a desktop with its own screen that shares this filesystem but not the person's session. It starts by itself when a program started by `{{bash_tool}}` connects to its screen or when an action needs it, and runs until you `close` it; `start` starts it at once, optionally at another screen size. `close` ends it and every program on it: close it as soon as you no longer need the screen.

Each call lets the screen settle (at most {{idle_timeout_ms}} ms) after each change and ends with a screenshot unless nothing changed since your last one; `screenshot` and `zoom` always return an image. The first failing action stops the rest.

- Coordinates stay full-screenshot pixels after `zoom`, which shows `region` at full resolution for small text and dense controls.
- Batch steps whose outcome you can predict, such as clicking a field, typing and pressing `Return`.
- Keyboard shortcuts reach menus, lists and dropdowns more reliably than the pointer.
- `launch` waits up to {{window_timeout_ms}} ms for the program's window.
