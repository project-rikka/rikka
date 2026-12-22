+++
name = "View"

[params]
source = "\"program\" for the timeline as it plays (the default), or a media file path or id."
at = "Up to {{most_frames}} times to show."
from = "Start of a span to sample evenly, or to search for cuts."
to = "End of that span."
count = "Frames sampled evenly across the span, up to {{most_frames}}; 12 when omitted."
cuts = "Show the last frame before and the first frame after every edit point in the span, in pairs."
width = "Pixels per frame, 32–{{largest_tile}}; {{tile}} when omitted, shrunk to keep the sheet within what a provider shows sharply."
+++

Shows frames to you and the person as one labelled contact sheet, left to right and top to bottom. Give `at`, `cuts`, or a span with `count`.
