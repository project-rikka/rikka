+++
name = "Export"

[params]
target = "video (the default), audio, still, or captions for the text items of a layer as .srt or .vtt."
quality = "high, standard or small; the person's last settings when omitted."
path = "Absolute path of the file to write; the extension follows the format. Beside the project, named after it, when omitted. Captions need one."
range = "all or marks (In to Out); all when omitted."
from = "Start of the span to render instead of `range`."
to = "End of the span to render instead of `range`."
at = "The frame a still shows; the playhead when omitted."
short_side = "Pixels on the shorter side of the picture; the project's size when omitted."
layer = "The layer whose captions to write; the one with the most text when omitted."
overwrite = "Replace a file already at the path; otherwise the name gains a number."
+++

Renders the project to a file while the person watches the progress, and answers where it landed once it is done.
