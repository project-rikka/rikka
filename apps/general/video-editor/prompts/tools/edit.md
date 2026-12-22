+++
name = "Edit"

[params]
name = "The undo step, in the person's language: \"Tighten the interview\"."
steps = "In order; each sees what the earlier ones did."
view = "true for the frames that changed, or View's `at`, `from`, `to`, `count`, `cuts`, `width`, to show them in the reply."
+++

Changes the project as one undo step: all steps land, or none and the reply says what is wrong.

- `clips` lists clip ids. A step that makes a clip can name it with `as`; later steps use that name as a clip and in times: "title.end".
- Linked clips (picture and its sound) join in unless `alone`.
- `clip.lay`: `media` is a path or id, `from` and `to` source times, `placing` overwrite (replaces what lies there) or insert (pushes every unlocked layer later). An empty project takes the first footage's format.
- `trim` and `roll` move an edge `by` or `to`; positive is later.
- New items start `at` the playhead for 3 s on the layer in front of what shows there, centered unless given a `position`. `wrap` 0 stops wrapping; "none" removes a `fill`, `stroke`, `shadow` or `band`.
- `item.set`, `effect.set` and `sound.level` change only what is given; an animated value changes at the playhead.
- `item.line` runs `from` [x, y] `to` [x, y]. `item.captions` styles all its lines alike.
- `effect` slots count from 1, top to bottom.
- `sound.level`: `volume` 0–200, `pan` −100 to 100.
