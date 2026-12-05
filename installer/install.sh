#!/bin/sh
#
# Run the Rikka NixOS installer from Rikka's flake.
#
#   curl -fsSL https://install.rikka.sh | sudo sh
#
# The live medium's nix fetches the installer prebuilt from Rikka's binary cache.
#
# The installer writes to disks, so this only runs from a live medium. A NixOS that
# is already installed adds Rikka to its own configuration instead; see $GUIDE.
# RIKKA_FORCE=1 runs it from an installed system anyway, and RIKKA_FLAKE runs the
# installer of another flake reference.
#
# POSIX sh: the live medium has bash, but this is the first thing that runs on
# somebody else's machine, so it aims at the narrowest shell there is.
#
set -eu

FLAKE=${RIKKA_FLAKE:-github:project-rikka/rikka}
SUBSTITUTER=https://rikka.cachix.org
PUBLIC_KEY=rikka.cachix.org-1:2xcLHbndKr7Wgm8QhuEwRiZ6mmsfVmbPF0j+dpM22ys=
GUIDE=https://github.com/project-rikka/rikka/blob/main/docs/en/installation.md#add-rikka-to-an-existing-nixos-system

die() {
    printf '\033[31merror:\033[0m %s\n' "$1" >&2
    exit 1
}

info() {
    printf '\033[36m==>\033[0m %s\n' "$1" >&2
}

require_x86_64() {
    [ "$(uname -m)" = x86_64 ] || die "unsupported CPU: $(uname -m). Rikka runs on x86_64 only."
}

require_live_medium() {
    [ "${RIKKA_FORCE:-}" = 1 ] && return 0
    case $(stat -f -c %T / 2>/dev/null) in
    tmpfs | ramfs | overlayfs | squashfs) return 0 ;;
    esac
    die "this system runs from its own disk; the installer is for a NixOS live medium and erases a disk. To add Rikka to this NixOS, follow $GUIDE"
}

require_nix() {
    command -v nix >/dev/null 2>&1 || die 'nix is not here; boot a NixOS live medium.'
}

main() {
    require_x86_64
    require_live_medium
    require_nix

    set -- nix --extra-experimental-features 'nix-command flakes' run \
        --option extra-substituters "$SUBSTITUTER" \
        --option extra-trusted-public-keys "$PUBLIC_KEY" \
        "$FLAKE#installer" -- "$@"

    info "running the installer from $FLAKE"

    # Run under this terminal. When this script is being piped, standard input is the
    # pipe, so the keyboard is taken from /dev/tty instead.
    if [ -t 0 ]; then
        exec "$@"
    elif [ -c /dev/tty ]; then
        exec "$@" </dev/tty
    else
        die 'no terminal. Run this from a tty.'
    fi
}

main "$@"
