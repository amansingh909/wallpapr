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

Early work. Scene wallpapers with image layers, effects and particles play
behind the desktop on every screen. Text, scripts, sound and parallax come
next; videos, GIFs, images and shader wallpapers after that.

## Running

Install the service and the command:

```
cargo install --path crates/wallpaprd
cargo install --path crates/wallpapr-cli
mkdir -p ~/.config/systemd/user ~/.config/wallpapr
cp dist/wallpaprd.service ~/.config/systemd/user/
cp dist/config.example.toml ~/.config/wallpapr/config.toml
systemctl --user daemon-reload
systemctl --user enable --now wallpaprd
```

Edit `~/.config/wallpapr/config.toml` to point `assets` at Wallpaper
Engine's assets folder and `library` at your wallpaper folders, then run
`wallpapr reload`.

Commands:

- `wallpapr set <folder, name or title> [--screen NAME]` plays a wallpaper on
  every screen, or on one.
- `wallpapr status` shows each screen and what it is doing.
- `wallpapr list` lists the library, with a reason next to anything that
  cannot play yet.
- `wallpapr pause`, `wallpapr resume`, `wallpapr clear [--screen NAME]`,
  `wallpapr reload`, `wallpapr snapshot <SCREEN> <file.png>`, `wallpapr quit`.

A screen pauses by itself when windows hide nearly all of it (on COSMIC),
and wallpapers run at a lower frame rate and resolution on battery. Wallpapr
draws on the background layer above COSMIC's own background; when wallpaprd
stops or a screen is cleared, COSMIC's background shows again. Logs go to
the journal: `journalctl --user -u wallpaprd`.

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
