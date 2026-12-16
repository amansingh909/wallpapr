# Configuration

Wallpapr keeps its settings in `~/.config/wallpapr/config.toml` (or under `$XDG_CONFIG_HOME` when that is set). The app's Settings page edits this file, and changes apply at once. If you edit it by hand, run `wallpapr reload` afterwards.

A missing setting takes its default, so an empty file is valid. Numbers outside their range are brought back into it. A complete example with every default is installed as `config.example.toml` (in `/usr/share/doc/wallpapr` for the `.deb`, or `~/.local/share/doc/wallpapr` for `install.sh`), and is in [dist/config.example.toml](../dist/config.example.toml).

If the file has a mistake, Wallpapr runs on the defaults and says so in `wallpapr status` and at the top of the app. Saving from the app then keeps your broken file as `config.toml.bak` before writing a new one.

## Wallpapers

| Setting | Default | Meaning |
|---|---|---|
| `assets` | not set | Wallpaper Engine's `assets` folder. When it is not set, Wallpapr looks in Steam's usual places: `~/.steam/steam`, `~/.local/share/Steam` and the Flatpak Steam folder, each under `steamapps/common/wallpaper_engine/assets`. A leading `~/` means your home folder. |
| `library` | `[]` | Extra folders of wallpapers. A folder can be one wallpaper (it has a `project.json`) or hold wallpapers one level down. Wallpapr always adds `~/.local/share/wallpapr/library`, your Steam Workshop downloads for Wallpaper Engine (`steamapps/workshop/content/431960` in each usual Steam folder) and Wallpaper Engine's sample scenes. |

## Quality

| Setting | Default | Meaning |
|---|---|---|
| `fps` | `30` | Frame rate limit, 1 to 144. The app offers 15, 24, 30 and 60. |
| `render_scale` | `1.0` | Scenes render at this fraction of the screen size, 0.25 to 1.0, then scale up. `0.75` draws a bit over half the pixels. |
| `particles` | `true` | Particles (rain, smoke, sparks, fog) on or off. |
| `particle_speed` | `1.0` | Default particle speed, 0.05 to 4. `1.0` is each scene's own; `0.5` is half speed. |
| `particle_size` | `1.0` | Default particle size, 0.1 to 4. `1.0` is each scene's own. |
| `gpu` | `"integrated"` | `"integrated"` renders on the graphics your desktop uses and keeps a separate NVIDIA card asleep. `"nvidia"` lets the NVIDIA driver load. Applies when the service starts. |

A wallpaper can have its own particle speed and size; set them on the Wallpapers page of the app. Those are kept with the rest of Wallpapr's state in `~/.local/state/wallpapr/state.json`.

## When something covers a screen

Each of these is `"run"` (keep playing), `"pause"` (hold the current frame, no drawing) or `"stop"` (unload the wallpaper to free its memory and show COSMIC's own background). Each screen follows the rules on its own, and when several apply, the strongest wins.

| Setting | Default | Applies when |
|---|---|---|
| `fullscreen` | `"pause"` | A fullscreen window is on that screen. |
| `maximized` | `"pause"` | A maximized window is on that screen. |
| `covered` | `"pause"` | Windows hide at least `covered_fraction` of the screen. |
| `covered_fraction` | `0.95` | How much of the screen counts as hidden, from 0.5 to 1.0. |
| `focused` | `"run"` | The focused window, from any app, is on that screen. |
| `unused_screen` | `"run"` | The focused window is on another screen. |

The rules about windows need COSMIC, which tells Wallpapr where windows are. `wallpapr status` shows whether they are available.

## Battery

| Setting | Default | Meaning |
|---|---|---|
| `on_battery` | `"saver"` | On battery: `"run"`, `"saver"` (see below), `"pause"` or `"stop"`. |
| `battery_below` | `20` | On battery, pause every screen below this charge, in percent, 0 to 100. `0` never pauses. |

The battery saver's own table:

```toml
[saver]
fps = 15
render_scale = 0.75
max_particles = 1000
```

## General

| Setting | Default | Meaning |
|---|---|---|
| `start_at_login` | `false` | Start Wallpapr when you log in. Turning it on in the app writes and enables a systemd user service, `~/.config/systemd/user/wallpaprd.service`. |
| `tray` | `true` | An icon in the top panel to pause, see what each screen plays, open the app or stop Wallpapr. |

## Files

| Path | What |
|---|---|
| `~/.config/wallpapr/config.toml` | These settings |
| `~/.local/state/wallpapr/state.json` | What each screen plays and per-wallpaper options |
| `~/.local/share/wallpapr/library/` | A library folder that is always included |
| `$XDG_RUNTIME_DIR/wallpapr.sock` | The socket the app and the `wallpapr` command talk to |
