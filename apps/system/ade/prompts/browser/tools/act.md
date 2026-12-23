+++
name = "Act"

[params]
steps = "Run in order; the first that fails stops the rest."
then = "What the reply shows: `changes` (default), `elements`, `text`, `picture` or `nothing`."
tab = "Tab number; the active tab when omitted."
+++

Works a page like a person. A `target` is an element number such as `e12`, or `[x, y]` in pixels of the last whole picture.

- Clicking scrolls to the element first. `type` replaces a field's text unless `keep`; `submit` presses Enter.
- `select` is for real select boxes; click your way through custom ones.
- `wait` with `text` for something slower than a page load; loads and redraws are waited for already.
- A dialog of the page stops the steps; answer it with `dialog`.
- A link that opens a new tab makes that tab active, and the reply says so.
