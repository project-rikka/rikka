# Rikka

A Linux-only operating system built around its own Wayland compositor. This file holds the rules; project memory holds the map and the details.

## Build

- Bazel owns every build, test, lint and install. Bazel evaluates the flake for the toolchain, native libraries and pinned assets (`@nix//:paths.bzl`). Built code never names a store path: programs find shipped files through `rikka-shipped`.
- Bazel never runs on this machine. The `bazel` of `nix develop` is Remote Bazel through the project's patched `bb` (`nix/packages/bb`), authenticated by `BUILDBUDDY_API_KEY` in the main checkout's `.env`: it mirrors the checkout, committed or not, onto a BuildBuddy runner whose Bazel executes remotely. Outputs stay remote; `bazel --fetch_outputs=true build <targets>` fetches them into `.bazel/remote/`. `bazel run` builds remotely, fetches the program and its runfiles, realises the Nix store paths they name and runs it here. Changes a command makes to source files (lockfiles, repins) come back as a three-way patch.
- While BuildBuddy is usable, never build or test on this machine on your own initiative. If it was usable and stops being usable, stop and report; never fall back to a local build. Build locally only when the person asks: `nix develop .#bazel --command bazel <command> --config=local`, or `common --config=local` in `user.bazelrc`, which xtask's own builds read too. GitHub Actions also uses `nix develop .#bazel`, Bazel itself with remote execution.
- Changing `nix/`, the flake, the toolchain or `third_party/rust/Cargo.lock` changes the executor images: push and wait for `rbe-image.yml` instead of building locally. Keep the `core` bundle lean; paths only programs run here need go in their own bundle or in `shipped` in `nix/bazel.nix`. Run `nix flake check --no-build` after shell or flake changes.
- Rust targets use `rikka_library`, `rikka_proc_macro`, `rikka_binary` and `rikka_test` from `//bazel/rust:defs.bzl`, never `rust_*`. Name `srcs`, `crate_root` or `data` only when they differ from the default layout, and list exactly the crates a target's own sources use.
- Third-party crates are declared once in `third_party/rust/crates.MODULE.bazel` and used as `@crates//:<name>`. After changing one, repin with `bazel build --nobuild --repo_env=CARGO_BAZEL_REPIN=1 //...`.
- Product code is Rust. The exceptions are Slang shaders (`rikka_shaders` from `//bazel/slang`, in `<crate>/shaders/`), the Astro websites (`//bazel/astro`), the Chromium engine, scripts that run inside web pages, and the comparators of `benchmarks/`. Generated code comes from small `rikka_binary` tools through `run_binary`.

## Layout

- Libraries live only in `crates/<layer>/rikka-<name>`, named after their folder; app-private ones in `apps/<group>/<app>/crates/`, grouped as `crates/<prefix>/<prefix>-<name>` with visibility per group where an app's crates span several prefixes (Social's services). Executables live only in `apps/system/` (Linux-only session apps), `apps/general/` (also Windows) and `system/` (compositor, shell, services).
- Layers are Bazel visibility: internal crates serve only `crates/`, `benchmarks/` and `xtask`; public crates are `//visibility:public`; app-private crates serve only their app. There is no facade crate.
- `engine/chromium/` pins a release of the Chromium engine, which [rikka-chromium](https://github.com/project-rikka/rikka-chromium) builds on GitHub Actions. Change its protocol there first, then copy the `.proto` files into `rikka-engine-protocol` and adapt `rikka-web`; `chromium-follow` proposes both.
- `benchmarks/` is outside the product build: `bench_*` macros from `//benchmarks:defs.bzl`, comparator crates from `@bench_crates`.
- Only `apps/general/` and the crates they reach build for Windows. Split platforms into `#[cfg(unix)]` / `#[cfg(windows)]` modules behind one API, take Windows APIs only from `@crates//:windows`, `select` on `@platforms//os:*`, and give Linux-only targets `target_compatible_with = ["@platforms//os:linux"]`.

## Comments

- Rust, Bazel files and Nix carry no comments. The one exception is `///` and `//!` documentation on public API items of library crates; private items and binaries carry none. Generated files keep their generator's headers.

## Tests

- Tests live only in a crate's `tests/`: `main.rs` with one `mod` per topic, heavy suites in `large.rs` (`large = True`, run by `--config=full`), suites on the real engine in `chromium.rs` (`chromium = True`). `src/` holds no test code.
- Test through the public API. Never widen visibility for a test; extract the logic into its own crate (an app's into an app-private crate).
- Tests are hermetic and run remotely, so none needs this machine's hardware; test through seams (fake devices, `rikka-test-bus`, the headless compositor). `gpu = True` suites run on lavapipe, so they may not depend on vendor output or on Vulkan Video, DRM nodes or dmabufs.
- Each test has 60 s (`limit` raises it). Near-identical cases are one table-driven test, big expected data lives in `tests/data/`, and shared helpers are `testonly` `rikka-test-*` crates.

## Motion

- Every state change of every component moves: values crossfade or roll (numbers digit by digit), arrivals pop or unfold, departures leave as ghosts, lists glide, panes turn as pages, selections slide as a pill, popups pop from their anchor, layouts reshape. A feature is done only when each of its state changes moves.
- Motion is Material 3 standard through `rikka_ui::motion` only: name its tokens, transitions and helpers, never durations, curves or springs. Apps keep no motion code of their own; missing vocabulary goes into the toolkit.
- Expressive bounce is only for arrival and reshaping: windows opening, maximizing and tiling, workspace switches, small surfaces that `emerge()`, panels and cards that swell (`SWELL`), and the switch thumb. Nothing else overshoots.
- Direct manipulation follows the input unsmoothed. Glass slides, never fades. Lazy collection cells carry no keyed transitions. Live media and web views are never faded.

## Commands

| Task | Command |
|---|---|
| Build | `bazel build <targets>` |
| Check (build, clippy, format, tests; programs are linked only where tests run them) | `bazel test --config=check <targets>` |
| Full verification (also links every program, as CI does) | `bazel test --config=lint <targets>` |
| Heavy (`large`) tests too | `bazel test --config=full <targets>` |
| Build and lint for Windows | `bazel build --config=windows --config=lint <targets>` |
| A GPU suite on this machine's GPU (debugging only) | `RIKKA_TEST_GPU=system bazel run <test target> -- <test>` |
| Format edited files | `rustfmt --edition 2024 <files>` |
| Run the compositor and shell in a window | `bazel run //xtask -- compositor` |
| Run an app | `bazel run //xtask -- app <program>` |
| Benchmarks | `bazel test //benchmarks:parity`, `bazel run --config=bench //benchmarks/<suite>:<program>` |
| Release on GitHub Actions (the only way to make a version) | `bazel run //xtask -- release (--patch \| --minor \| --major \| --version <x.y.z>) [--dry-run]` |

- While editing, run only the narrowest command: `bazel build` of the crate you change, `bazel test <target> --test_arg=<test>` for the behaviour at hand.
- When done, format the edited Rust files and run `bazel test --config=check //...` once, plus `--config=full` over touched packages with `large` tests. After changing a public crate's API, also build `//<crate>:<name>_doc`.
- Never delete caches to fix a build; `bazel clean` is only for an intentional reset.
