#!{bash}
set -eu
if [ -z "${BUILD_WORKSPACE_DIRECTORY:-}" ]; then
    echo "{label}: start it with bazel run" >&2
    exit 1
fi
sources="$PWD/{sources}"
read -r digest <"$PWD/{digest}"
cache="${XDG_CACHE_HOME:-$HOME/.cache}/{cache}"
entry="$cache/{version}-$digest"
link="$BUILD_WORKSPACE_DIRECTORY/{destination}"

if [ ! -d "$entry" ]; then
    mkdir -p "$cache"
    staging="$(mktemp -d "$cache/.staging.XXXXXX")"
    trap '[ ! -e "$staging" ] || { chmod -R u+w "$staging"; rm -rf "$staging"; }' EXIT
    (cd "$staging" && "{jar}" --extract --file "$sources")
    chmod -R a-w "$staging"
    if ! mv -T "$staging" "$entry"; then
        [ -d "$entry" ] || exit 1
    fi
fi
touch "$entry"

if [ -d "$link" ] && [ ! -L "$link" ]; then
    rm -rf "$link"
fi
ln -sfn "$entry" "$link"

find "$cache" -mindepth 1 -maxdepth 1 -type d -mtime +{retention_days} -print0 |
    while IFS= read -r -d '' stale; do
        chmod -R u+w "$stale"
        rm -rf "$stale"
    done

echo "linked $link to the Minecraft {version} sources in $entry"
