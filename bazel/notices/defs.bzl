"""Rikka's licence and third-party notices, placed alike in every portable archive."""

NoticesInfo = provider(
    doc = "Notice files and the archive entry each is placed at.",
    fields = {
        "placements": "list of `struct(file, entry)`",
    },
)

def _notices_impl(ctx):
    placements = []
    for target, entry in ctx.attr.files.items():
        files = target.files.to_list()
        if len(files) != 1:
            fail("{} must be exactly one file".format(target.label))
        placed = ctx.actions.declare_file("{}/{}".format(ctx.label.name, entry))
        ctx.actions.symlink(output = placed, target_file = files[0])
        placements.append(struct(file = placed, entry = entry))
    return [
        DefaultInfo(files = depset([placement.file for placement in placements])),
        NoticesInfo(placements = placements),
    ]

notices = rule(
    implementation = _notices_impl,
    doc = "Notice files laid out under `<name>/` at their archive entries.",
    attrs = {
        "files": attr.label_keyed_string_dict(allow_files = True, mandatory = True, doc = "files and their entries"),
    },
)
