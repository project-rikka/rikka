#!{bash}
set -eu
if [ -z "${BUILD_WORKSPACE_DIRECTORY:-}" ]; then
    echo "{label}: start it with bazel run" >&2
    exit 1
fi
runfiles="$PWD"
worktree="$BUILD_WORKSPACE_DIRECTORY"
if [ -n "${RIKKA_MINECRAFT_RUN:-}" ]; then
    game="$RIKKA_MINECRAFT_RUN"
else
    case "{run_scope}" in
        worktree)
            game="$worktree/{run_directory}"
            ;;
        main_checkout)
            common="$(git -C "$worktree" rev-parse --path-format=absolute --git-common-dir)"
            main="$(cd "$(dirname "$common")" && pwd -P)"
            game="$main/{run_directory}"
            if [ "$(cd "$worktree" && pwd -P)" != "$main" ]; then
                link="$worktree/{run_directory}"
                if [ -d "$link" ] && [ ! -L "$link" ]; then
                    echo "{label}: $link is a game directory of its own; move what it keeps into $game and remove it" >&2
                    exit 1
                fi
                ln -sfn "$game" "$link"
            fi
            ;;
    esac
fi
assets="$worktree/{assets_directory}"
natives="$game/natives"
mkdir -p "$assets" "$natives"
ln -sfn "$runfiles/{assets}/indexes" "$assets/indexes"
ln -sfn "$runfiles/{assets}/objects" "$assets/objects"
disable_ansi=true
if [ -t 1 ]; then
    disable_ansi=false
fi
cd "$game"
export LD_LIBRARY_PATH="{library_path}"
exec "{java}" {jvm_arguments} \
    -Dfabric.development=true \
    -Dfabric.defaultModDistributionNamespace={namespace} \
    -Dfabric.defaultMixinRemapType={remap_type} \
    -Dfabric.log.disableAnsi="$disable_ansi" \
    -Dlog4j2.formatMsgNoLookups=true \
    -Dlog4j.configurationFile="{log4j}" \
    -classpath "{classpath}" \
    {main_class} \
    --gameDir "$game" \
    --assetsDir "$assets" \
    --assetIndex {asset_index} \
    "$@"
