#!/usr/bin/env bash
# Runs the tests of one libtest program, each in its own process and scratch tree with `limit`
# seconds and `jobs` at once, or all in one process for a `shared` suite. Every test leaves its log
# in `results/<number>` and prints `result<TAB>status<TAB>microseconds<TAB>number<TAB>name`.
set -u

program=$1 limit=$2 jobs=$3 shard=$4 shards=$5 runner=$6
shift 6
results="$PWD/results"
passed="$PWD/passed"
workspace="$PWD"
mkdir -p "$results"
cd "$PACKAGE_FOLDER" || exit
unset PACKAGE_FOLDER

scratch="$(mktemp -d /tmp/rikka-test.XXXXXX)"
trap 'rm -rf "$scratch"' EXIT
mkdir -p "$scratch/driver/mesa" "$scratch/driver/nvidia"
export MESA_SHADER_CACHE_DIR="$scratch/driver/mesa"
export __GL_SHADER_DISK_CACHE_PATH="$scratch/driver/nvidia"

isolate() {
    local root="$scratch/$1"
    mkdir -p "$root"/{home,config,data,state,cache,runtime,tmp,system}
    chmod 700 "$root/runtime"
    export HOME="$root/home"
    export XDG_CONFIG_HOME="$root/config"
    export XDG_DATA_HOME="$root/data"
    export XDG_STATE_HOME="$root/state"
    export XDG_CACHE_HOME="$root/cache"
    export XDG_CONFIG_DIRS="$root/system"
    export TMPDIR="$root/tmp" TMP="$root/tmp" TEMP="$root/tmp" TEMPDIR="$root/tmp"
    export DBUS_SYSTEM_BUS_ADDRESS="unix:path=$root/runtime/no-system-bus"
    export XDG_RUNTIME_DIR="$root/runtime"
}

microseconds() {
    local now=$EPOCHREALTIME
    echo "${now/./}"
}

declare -A done=()
if [ -e "$passed" ]; then
    while IFS= read -r name; do
        done[$name]=1
    done <"$passed"
fi

isolate list
if ! listing="$("$workspace/$program" "$@" --list --format=terse 2>"$results/list")"; then
    cat "$results/list" >&2
    exit 1
fi
rm -f "$results/list"

selected=()
position=0
while IFS= read -r line; do
    case $line in
    *": test") ;;
    *) continue ;;
    esac
    name="${line%: test}"
    if [ $((position % shards)) -eq "$shard" ] && [ -z "${done[$name]:-}" ]; then
        selected+=("$name")
    fi
    position=$((position + 1))
done <<<"$listing"

if [ "$runner" = shared ]; then
    [ "${#selected[@]}" -gt 0 ] || exit 0
    isolate shared
    started=$(microseconds)
    timeout --kill-after=10 "$limit" "$workspace/$program" "$@" --exact "${selected[@]}" \
        </dev/null >"$results/0" 2>&1
    status=$?
    elapsed=$(($(microseconds) - started))
    for name in "${selected[@]}"; do
        outcome=0
        if [ "$status" -ne 0 ] && ! grep -qxF "test $name ... ok" "$results/0"; then
            outcome=$status
        fi
        printf 'result\t%d\t%d\t0\t%s\n' "$outcome" $((elapsed / ${#selected[@]})) "$name"
    done
    exit "$status"
fi

declare -A names=() numbers=() begun=()
failures=0

collect() {
    local pid status=0 number
    wait -n -p pid || status=$?
    kill -KILL -- "-$pid" 2>/dev/null
    number=${numbers[$pid]}
    printf 'result\t%d\t%d\t%d\t%s\n' "$status" $(($(microseconds) - begun[$pid])) "$number" "${names[$pid]}"
    [ "$status" -eq 0 ] || failures=$((failures + 1))
    rm -rf "${scratch:?}/$number"
    unset "names[$pid]" "numbers[$pid]" "begun[$pid]"
}

number=0
for name in "${selected[@]}"; do
    if [ "${#names[@]}" -ge "$jobs" ]; then
        collect
    fi
    (
        isolate "$number"
        exec timeout --kill-after=10 "$limit" "$workspace/$program" "$@" --exact "$name" --test-threads=1 </dev/null
    ) >"$results/$number" 2>&1 &
    names[$!]=$name
    numbers[$!]=$number
    begun[$!]=$(microseconds)
    number=$((number + 1))
done
while [ "${#names[@]}" -gt 0 ]; do
    collect
done

[ "$failures" -eq 0 ]
