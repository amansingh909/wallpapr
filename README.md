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
behind the desktop on every screen, and the Wallpapr app picks wallpapers
and changes settings. Text, scripts, sound and parallax come next; videos,
GIFs, images and shader wallpapers after that.

## Running

Wallpapr has three parts: `wallpaprd`, the background service that draws
the wallpapers; `wallpapr-app`, the window for picking wallpapers and
changing settings; and `wallpapr`, the command line. Install all three and
the app's menu entry:

```
cargo install --path crates/wallpaprd
cargo install --path crates/wallpapr-cli
cargo install --path crates/wallpapr-app
mkdir -p ~/.local/share/applications
cp dist/io.github.amansingh909.Wallpapr.desktop ~/.local/share/applications/
```

`cargo install` puts them in `~/.cargo/bin`, which needs to be on the
desktop session's `PATH` for the menu entry to start the app.

### The app

Open Wallpapr from the app list. It starts the background service when it
is not running; closing the window leaves the wallpapers playing.

- **Wallpapers** shows your library as a grid. Pick one to see it larger,
  choose the screens to show it on, set its own particle speed and size if
  you like, and press Apply. Wallpapers that cannot play yet are dimmed,
  with the reason in their tooltip.
- **Settings** has what happens when a window is fullscreen or maximized,
  when windows cover a screen, when another app is focused on a screen,
  and on the screen you are not using (keep running, pause, or stop, which
  unloads the wallpaper and shows the desktop's own background). It also
  has the battery rules, frame rate, resolution, particles, the Wallpaper
  Engine assets folder, your wallpaper folders, the graphics card, and
  starting Wallpapr when you log in. Changes apply right away.

The settings live in `~/.config/wallpapr/config.toml`; see
`dist/config.example.toml` for every setting and its default.

### Without the app

To run the service on its own, install the user service and a settings file:

```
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

By default a screen pauses when a window on it is fullscreen or maximized
or windows hide nearly all of it (on COSMIC), and wallpapers run at a lower
frame rate and resolution on battery. Wallpapr draws on the background
layer above COSMIC's own background; when wallpaprd stops or a screen is
cleared, COSMIC's background shows again. Logs go to the journal:
`journalctl --user -u wallpaprd`.

## Building

```
cargo build --release
```

Needs Rust 1.88 or newer, an OpenGL ES 3 capable GPU with EGL, and for the
app GTK 4.14 or newer (`libgtk-4-dev` on Debian and Ubuntu based systems).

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
