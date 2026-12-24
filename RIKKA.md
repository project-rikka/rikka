# Rikka

A Linux-only operating system built around its own Wayland compositor. This file holds the rules; project memory holds the map and the details.

## Build

- Cargo describes the workspace and `cargo rikka` (`tools/cargo-rikka`) builds, checks, tests and runs it: it takes Cargo's own plan, turns every compilation, build script and test run into a sandboxed step and never runs the same step twice. The dev shell (`nix develop`) provides it, the toolchain and the libraries. Built code never names a store path: programs find shipped files through `rikka-shipped`.
- `BUILDBUDDY_API_KEY` decides where steps run: with a key they run on BuildBuddy, where outputs stay and only the programs asked for come back; without one they run on this machine. The environment is asked first, then the worktree's own `.env`, then the main checkout's, so worktrees need no copy; the first that names the key wins, and an empty value means this machine (`BUILDBUDDY_API_KEY= cargo rikka …` for one command). Never edit `.env` or empty the key on your own initiative.
- When BuildBuddy fails while remote builds are on, stop and report; never fall back to a local build.
- Results live in `~/.cache/cargo-rikka`, shared by every worktree. There is no `target` folder of intermediate files; `target/` holds only programs and session trees that were run.
- Changing `nix/`, the flake, the toolchain or the locked `libspa-sys` and `pipewire-sys` may change the executor images: push and wait for `rbe-image.yml` before building remotely. Keep the core image lean; paths only programs run here need go in the `programs` bundle or `shipped` of `nix/build.nix`. Run `nix flake check --no-build` after shell or flake changes.
- Manifests inherit the version, edition, lints and dependency versions of the root `Cargo.toml`. A package lists exactly the crates its own sources use; `cargo rikka check` rejects the rest. Features of third-party crates are declared at the root, and resolution unifies them across the workspace.
- `[package.metadata.rikka]` holds what Cargo cannot say: `visibility`, `test-only`, `platforms`, `inputs` (files outside the package that its sources read), `build-shards`, `windows` (what its Windows programs ship) and, per test, `[package.metadata.rikka.test.<name>]` with `gpu`, `chromium`, `large`, `shared`, `limit`, `shards` and `inputs`. A step sees only its own package, its dependencies and these inputs.
- Development builds compile with Cranelift. A crate Cranelift cannot compile, that catches panics or that computes heavily gets `codegen-backend = "llvm"` in the root manifest's `[profile.dev.package]`. Tests compile with LLVM without optimization.
- Product code is Rust. The exceptions are Slang shaders (in `<crate>/shaders/`, compiled by `rikka-shader-build` from the build script), the Astro websites (`npm` in `website/`), the Chromium engine, scripts that run inside web pages, and the comparators of `benchmarks/`. Generated code comes from build scripts into `OUT_DIR`; committed generated files come from `cargo xtask` and a test keeps them fresh.

## Layout

- Libraries live only in `crates/<layer>/rikka-<name>`, named after their folder; app-private ones in `apps/<group>/<app>/crates/`, grouped as `crates/<prefix>/<prefix>-<name>` with visibility per group where an app's crates span several prefixes (Social's services). Executables live only in `apps/system/` (Linux-only session apps), `apps/general/` (also Windows) and `system/` (compositor, shell, services).
- Layers are each package's declared `visibility`, which `cargo rikka check` enforces: internal crates serve `crates/**`, `benchmarks/**` and `xtask/**`; app-private crates serve only their app; a crate without `visibility` is public. There is no facade crate.
- `engine/chromium/` pins a release of the Chromium engine, which [rikka-chromium](https://github.com/project-rikka/rikka-chromium) builds on GitHub Actions. Change its protocol there first, then copy the `.proto` files into `rikka-engine-protocol` and adapt `rikka-web`; `chromium-follow` proposes both.
- `benchmarks/` is a workspace of its own, with its own lock file, so comparators never reach the product. `bench-native` compiles the C and C++ ones from the archives their packages pin.
- Only `apps/general/` and the crates they reach build for Windows. Split platforms into `#[cfg(unix)]` / `#[cfg(windows)]` modules behind one API, take Windows APIs only from the `windows` crate, put platform dependencies in `[target.'cfg(…)'.dependencies]`, and give Linux-only packages `platforms = ["linux"]`.

## Comments

- Rust, manifests and Nix carry no comments. The one exception is `///` and `//!` documentation on public API items of library crates; private items and binaries carry none. Generated files keep their generator's headers.

## Tests

- Tests live only in a crate's `tests/`: `main.rs` with one `mod` per topic, heavy suites in `large.rs` (`large = true`, run by `--large`), suites on the real engine in `chromium.rs` (`chromium = true`). Each is a `[[test]]` of the manifest. `src/` holds no test code.
- Test through the public API. Never widen visibility for a test; extract the logic into its own crate (an app's into an app-private crate).
- Tests are hermetic, so none needs this machine's hardware; test through seams (fake devices, `rikka-test-bus`, the headless compositor). They run in their package's folder, each in a process and scratch tree of its own, and a result is reused until an input changes. `gpu = true` suites run on lavapipe, so they may not depend on vendor output or on Vulkan Video, DRM nodes or dmabufs.
- Each test has 60 s (`limit` raises it). Near-identical cases are one table-driven test, big expected data lives in `tests/data/`, and shared helpers are `test-only` `rikka-test-*` crates.

## Motion

- Every state change of every component moves: values crossfade or roll (numbers digit by digit), arrivals pop or unfold, departures leave as ghosts, lists glide, panes turn as pages, selections slide as a pill, popups pop from their anchor, layouts reshape. A feature is done only when each of its state changes moves.
- Motion is Material 3 standard through `rikka_ui::motion` only: name its tokens, transitions and helpers, never durations, curves or springs. Apps keep no motion code of their own; missing vocabulary goes into the toolkit.
- Expressive bounce is only for arrival and reshaping: windows opening, maximizing and tiling, workspace switches, small surfaces that `emerge()`, panels and cards that swell (`SWELL`), and the switch thumb. Nothing else overshoots.
- Direct manipulation follows the input unsmoothed. Glass slides, never fades. Lazy collection cells carry no keyed transitions. Live media and web views are never faded.

## Commands

| Task | Command |
|---|---|
| Compile | `cargo rikka build -p <package>` |
| Check (format, clippy, layers, unused dependencies; links nothing) | `cargo rikka check [-p <package>]` |
| Test | `cargo rikka test -p <package> [<test>]` |
| Heavy (`large`) tests too | `cargo rikka test --large` |
| Check for Windows | `cargo rikka check --windows` |
| A GPU suite on this machine's GPU (debugging only, local builds) | `cargo rikka test --system-gpu -p <package> [<test>]` |
| Documentation of public crates | `cargo rikka doc [-p <package>]` |
| Format | `cargo rikka fmt` |
| Run a program | `cargo rikka run <program> [-- <arguments>]` |
| Run the compositor and shell in a window | `cargo xtask compositor` |
| Run an app as a dev instance | `cargo xtask app <program>` |
| Press random keys and buttons in a sandboxed program or desktop | `cargo xtask monkey [<program>] [--open <file>]` |
| Benchmarks | in `benchmarks/`: `cargo rikka test`, `cargo rikka run --release <program>` |
| Websites | in `website/`: `npm run check`, `npm run dev:<site>` |
| Release on GitHub Actions (the only way to make a version) | `cargo xtask release (--patch \| --minor \| --major \| --version <x.y.z>) [--dry-run]` |

- While editing, run only the narrowest command: `cargo rikka build -p` of the crate you change, `cargo rikka test -p <package> <test>` for the behaviour at hand.
- When done, run `cargo rikka fmt`, `cargo rikka check` and `cargo rikka test` once, plus `--large` over touched packages with `large` tests. After changing a public crate's API, also run `cargo rikka doc -p` on it.
- `--timings` lists the slowest steps. Never clear the cache to fix a build; `cargo rikka clean` drops what recent builds did not use.
- Releases compile on GitHub's own runners, split across parallel jobs, and never use BuildBuddy.
- After changing `tools/cargo-rikka` or the toolchain, `cargo rikka conform` compares every planned compilation with Cargo's own.
