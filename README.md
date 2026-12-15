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

## License

MIT. See `LICENSE`. Code ported from other MIT projects is listed in
`THIRD_PARTY_NOTICES.md`.
