{
  symlinkJoin,
  writeShellApplication,
  bb,
  coreutils,
  gitMinimal,
  ripgrep,
}:

# This machine's `bazel`: every command runs on a BuildBuddy remote runner (Remote Bazel) whose
# Bazel executes actions remotely, so Bazel never runs here. Outputs stay remote unless a command
# asks for them, changes the command makes to the repository's files come back, and `run` builds
# remotely and runs the program here.
let
  # Makes this machine's store hold every store path the given files, or the files in the given
  # folders, name, realising the workspace flake's Bazel bundles that hold them.
  realise = writeShellApplication {
    name = "rikka-realise";
    runtimeInputs = [
      coreutils
      ripgrep
    ];
    text = ''
      flake="''${BUILD_WORKSPACE_DIRECTORY:?bazel did not name the workspace}"
      store_path='/nix/store/[0-9abcdfghijklmnpqrsvwxyz]{32}-[A-Za-z0-9+._?=-]+'

      [ "$#" -gt 0 ] || exit 0
      mapfile -t named < <(rg --no-filename --only-matching --text --hidden --no-ignore \
        "$store_path" "$@" | sort -u)
      missing() {
        local path
        for path in "''${named[@]}"; do
          [ -e "$path" ] || echo "$path"
        done
      }

      if [ -n "$(missing)" ]; then
        mapfile -t bundles < <(nix eval --json "$flake#bazel.bundles" --apply builtins.attrNames |
          rg --only-matching '[a-z]+')
        for bundle in "''${bundles[@]}"; do
          nix build --no-link "$flake#bazel.bundles.$bundle"
          [ -n "$(missing)" ] || break
        done
      fi
      left="$(missing)"
      if [ -n "$left" ]; then
        echo "rikka-realise: no bundle of the flake holds these store paths:" >&2
        echo "$left" >&2
        exit 1
      fi
    '';
  };

  # Runs a program built remotely once the store holds what the program, its runfiles and the
  # shipped trees its run environment points at (`RIKKA_*_PATH`) name.
  localRun = writeShellApplication {
    name = "rikka-local-run";
    runtimeInputs = [
      realise
      ripgrep
    ];
    text = ''
      shipped="$(mktemp)"
      env | rg '^RIKKA_[A-Z0-9_]+_PATH=' > "$shipped" || true
      rikka-realise "$1" "$shipped" ''${RUNFILES_DIR:+"$RUNFILES_DIR"}
      rm -f "$shipped"
      exec "$@"
    '';
  };

  remote = writeShellApplication {
    name = "bazel";
    runtimeInputs = [
      bb
      gitMinimal
    ];
    text = ''
      cpus=16
      memory=16GB
      disk=50GB
      default_branch=main

      workspace="$(git rev-parse --show-toplevel 2>/dev/null)" || {
        echo "bazel: run it inside a checkout of Rikka" >&2
        exit 2
      }
      key="$("$workspace/bazel/buildbuddy/api-key")"
      export BUILDBUDDY_API_KEY="$key"
      export GIT_REPO_DEFAULT_BRANCH="$default_branch"

      exec bb remote \
        --runner_exec_properties=EstimatedCPU="$cpus" \
        --runner_exec_properties=EstimatedMemory="$memory" \
        --runner_exec_properties=EstimatedFreeDiskBytes="$disk" \
        --runner_exec_properties=remote-snapshot-save-policy=always \
        --remote_run_header="x-buildbuddy-platform.secret-env-overrides=BUILDBUDDY_API_KEY=$key" \
        --output_dir=.bazel/remote \
        --sync_back=true \
        --run_remotely=false \
        --local_run_under=${localRun}/bin/rikka-local-run \
        "$@"
    '';
  };
in
symlinkJoin {
  name = "rikka-remote-bazel";
  paths = [
    remote
    realise
    bb
  ];
}
