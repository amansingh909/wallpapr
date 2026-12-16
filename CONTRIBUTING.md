# Contributing to Wallpapr

Thanks for helping. Reports of wallpapers that play wrong are as useful as code: Wallpaper Engine scenes vary a lot, and every report shows something to fix.

## Reporting

- **A bug:** use the [bug report form](https://github.com/amansingh909/wallpapr/issues/new?template=bug_report.yml). It asks for `wallpapr status`, the version and your desktop.
- **A wallpaper that plays wrong:** use the [wallpaper form](https://github.com/amansingh909/wallpapr/issues/new?template=wallpaper_problem.yml) with the wallpaper's Workshop link and a screenshot. Check [What plays today](README.md#what-plays-today) first; sound, text, scripts, mouse parallax and 3D are known gaps.
- **An idea:** use the [feature form](https://github.com/amansingh909/wallpapr/issues/new?template=feature_request.yml).
- **A security problem:** see [SECURITY.md](SECURITY.md); please do not open a public issue.

## Building

You need Rust 1.88 or newer and the GTK 4 and Wayland development files. On Pop!_OS or Ubuntu:

```sh
sudo apt install build-essential pkg-config libgtk-4-dev libwayland-dev
cargo build --release
```

To try your build without installing it, run the service and the app from the build folder. Quit an installed Wallpapr first (`wallpapr quit`), since only one service runs at a time:

```sh
target/release/wallpaprd &
target/release/wallpapr-app
```

[docs/architecture.md](docs/architecture.md) is a tour of the code.

## Tests

```sh
cargo test --workspace
```

This runs everything that needs neither a GPU nor Wallpaper Engine's files, which is what CI runs. Tests that need more skip themselves. To turn them on, tell them where things are. The easiest place is a `.cargo/config.toml` in your checkout, which git ignores:

```toml
[env]
# Wallpaper Engine's assets folder, from your own copy.
WALLPAPR_ASSETS = "/home/you/.steam/steam/steamapps/common/wallpaper_engine/assets"
# A folder of test wallpapers, each a folder (or a link to one) named as the
# tests expect: gtr, itachi_old, beach, deep_space, eagleflag and the others
# listed in crates/wallpapr-testdata/src/lib.rs.
WALLPAPR_TESTDATA = "/home/you/wallpapr-testdata"
# Reference renders for `wallpapr-verify check`.
WALLPAPR_REFS = "/home/you/wallpapr-refs"
```

GPU tests also need an Intel or AMD render node.

**Live tests** draw on your actual desktop for a few seconds, so they only run when you ask:

```sh
WALLPAPR_LIVE=1 cargo test -p wallpapr-wayland
WALLPAPR_LIVE=1 scripts/live-e2e.sh
```

`wallpapr-verify` renders scenes offscreen: `render` saves a frame, `check` compares scenes with reference images, `batch` reports what each wallpaper loads, and `bench` times frames.

## Sending a change

- One change per pull request, with a clear description of what it does and how you tested it.
- A bug fix comes with a test that fails without the fix.
- Run these before you push; CI runs them too:

  ```sh
  cargo fmt --all
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  ```

- Update the docs when behavior changes: the README, `docs/`, the man pages in `dist/man`, and an entry under "Unreleased" in [CHANGELOG.md](CHANGELOG.md).
- Write comments and docs in plain language. Say what something does and why, for someone new to the code.
- **Never commit Wallpaper Engine files**: no assets, shaders, textures or Workshop wallpapers. They belong to their makers, and Wallpapr reads them from the user's own copy at run time.

By contributing, you agree that your contribution is licensed under the MIT license, like the rest of Wallpapr.

## Code of Conduct

Everyone taking part is expected to follow the [Code of Conduct](CODE_OF_CONDUCT.md).
