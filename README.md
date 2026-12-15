# Wallpapr

Wallpapr is a lightweight live wallpaper player for Linux, written in Rust.
Its first job is playing Wallpaper Engine scene wallpapers (the `scene.pkg`
kind from the Steam Workshop) on the COSMIC desktop, with videos, GIFs,
images and shader wallpapers to follow.

Wallpapr is an independent project. It is not made by, affiliated with or
endorsed by the developers of Wallpaper Engine. It reads wallpaper files you
already have; it ships none of Wallpaper Engine's own files. Scene wallpapers
need the `assets` folder from your own copy of Wallpaper Engine, which
Wallpapr reads at run time.

## Status

Early work. The current code renders scenes offscreen for testing; the
desktop service comes next.

## Building

```
cargo build --release
```

Needs Rust 1.85 or newer and an OpenGL ES 3 capable GPU with EGL.

## Test data

Tests that need real wallpapers read these environment variables and skip
when they are unset. Put them in a local, untracked `.cargo/config.toml`
under `[env]`:

| Variable | What it points at |
|---|---|
| `WALLPAPR_TESTDATA` | a folder of wallpaper folders, one per short name (`gtr`, `beach`, ...) |
| `WALLPAPR_ASSETS` | the `assets` folder of a Wallpaper Engine install |
| `WALLPAPR_REFS` | reference renders used by `wallpapr-verify check` |
| `WALLPAPR_RESEARCH` | the folder with the reference renderer used to make those references |

## Checking renders

`wallpapr-verify` renders scenes offscreen on the GPU the desktop uses:

| Command | What it does |
|---|---|
| `wallpapr-verify render <name> --out out.png` | renders 40 frames of the verify schedule and saves the last |
| `wallpapr-verify check <name>...` | compares each render with its reference image and fails on a mismatch |
| `wallpapr-verify batch [<name>...] [--json]` | loads and renders each wallpaper and reports ok, skipped pieces, missing files or failure |
| `wallpapr-verify bench <name>` | times frames at 2560x1440 and 1920x1080 |
| `wallpapr-verify sheet <name>... --out sheet.png` | puts the preview, the reference and Wallpapr's render side by side |
| `wallpapr-verify score a.png b.png` | scores two images with the check's metric |

`scripts/make-refs.sh` makes reference images with another open source
player, run in a sandbox. A `<name>` is looked up in `WALLPAPR_TESTDATA`;
a folder path works too.

## License

MIT. See `LICENSE`. Code ported from other MIT projects is listed in
`THIRD_PARTY_NOTICES.md`.
