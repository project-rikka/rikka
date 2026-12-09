"""Empty filegroups whose analysis realises a Nix bundle on this machine under `--config=realise`.

A rule whose actions or programs use a bundle's store paths depends on its label; the label adds no
input, so remote and local action keys stay equal, and a bundle no analysed target needs is never
downloaded.
"""

REALISED = struct(
    core = Label("@nix_core//:realised"),
    cross = Label("@nix_cross//:realised"),
    languages = Label("@nix_languages//:realised"),
    graphics = Label("@nix_graphics//:realised"),
    gecko = Label("@nix_gecko//:realised"),
    analyzer = Label("@nix_analyzer//:realised"),
    minecraft = Label("@nix_minecraft//:realised"),
)

def realising(*bundles):
    """The private attribute through which a rule's targets realise `bundles`, labels of `REALISED`."""
    return {"_realised": attr.label_list(default = list(bundles))}
