# Troubleshooting

Start with `wallpapr status`. It lists each screen, the wallpaper it plays, and whether it is showing, paused or stopped, with the reason, for example `paused: a window is maximized` or `paused: on battery`.

## Where the logs are

- **Started at login:** Wallpapr runs as a systemd user service, so `journalctl --user -u wallpaprd` shows its log. Add `-f` to follow it live.
- **Started by the app:** the service has no log file. To see one, quit it with `wallpapr quit`, then run it in a terminal:

  ```sh
  RUST_LOG=debug wallpaprd
  ```

  Open the app or use `wallpapr set` from another terminal while it runs.

## Common problems

### "Wallpaper Engine's assets folder was not found"

Wallpapr needs the `assets` folder from your own copy of Wallpaper Engine. Install Wallpaper Engine through Steam (turn on Steam Play for it under Properties, Compatibility); you do not need to run it. Wallpapr looks in `~/.steam/steam`, `~/.local/share/Steam` and the Flatpak Steam folder. If your Steam library is somewhere else, set the folder in Settings, under General.

### The library is empty

Wallpapr lists your Steam Workshop downloads for Wallpaper Engine, Wallpaper Engine's sample scenes, `~/.local/share/wallpapr/library`, and any folders you add in Settings. Subscribe to scene wallpapers on the Steam Workshop and let Steam download them, or add a folder that holds wallpaper folders (each with a `project.json`). Press F5 in the app to look again.

### A wallpaper is dimmed and will not play

Hover over it to see why. Video, web and application wallpapers, and full 3D scenes, are not supported yet.

### A wallpaper plays, but parts are missing or look wrong

Sound, text layers, scripts, particles that spawn other particles, mouse parallax and 3D layers are not supported yet, so a scene that uses them plays without those parts. If something else looks wrong, please [open a "Wallpaper plays wrong" issue](https://github.com/amansingh909/wallpapr/issues/new/choose) with the wallpaper's Workshop link and a screenshot.

### The wallpaper stops moving

It is paused on purpose more often than not. `wallpapr status` gives the reason. The rules live in Settings, under "When something covers a screen" and "Battery". To pause or resume everything by hand, use the top panel icon or `wallpapr pause` and `wallpapr resume`.

### COSMIC's own background shows instead of the wallpaper

A screen whose rule says "stop" shows COSMIC's background on purpose until the rule no longer applies. Otherwise, run `wallpapr status`: a screen with `no wallpaper` needs `wallpapr set`, and `failed:` comes with the reason. If a wallpaper was set and the screen still shows COSMIC's background, run `wallpapr clear` and set it again, and please report it.

### It uses too much GPU or battery

Lower the frame rate or the render resolution in Settings, turn particles off, or set "On battery" to battery saver, pause or stop. Heavier scenes cost more; a scene with many effects layers costs several times a simple one.

### The top panel icon is missing

The icon needs COSMIC's status area applet in your panel, and the **Show an icon in the top panel** switch on in Settings. If the panel starts after Wallpapr, the icon appears as soon as the panel is ready.

### The app opens, but says the service is not running

The app starts the service when it opens. If that fails, the reason shows at the top of the window. Try `wallpaprd` in a terminal to see the error, and check the log (above).

## Starting over

- Reset the settings: quit Wallpapr, move `~/.config/wallpapr/config.toml` aside, and start it again.
- Forget what each screen plays: quit Wallpapr and remove `~/.local/state/wallpapr/state.json`.
- Turn off start at login by hand: `systemctl --user disable --now wallpaprd.service`.

## Reporting a bug

Please include:

- the output of `wallpapr status`
- the version, from `wallpapr --version`
- your desktop and graphics, for example "Pop!_OS 24.04, COSMIC, Intel Iris Xe"
- for a wallpaper problem, its Workshop link
- the relevant part of the log

The [issue forms](https://github.com/amansingh909/wallpapr/issues/new/choose) ask for each of these.
