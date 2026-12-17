<p align="center">
  <img src="assets/brand/banner.png" alt="Wallpapr: live wallpapers for the COSMIC desktop" width="100%">
</p>

<p align="center">
  <a href="https://github.com/amansingh909/wallpapr/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/amansingh909/wallpapr/actions/workflows/ci.yml/badge.svg"></a>
  <a href="https://github.com/amansingh909/wallpapr/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/amansingh909/wallpapr?sort=semver&color=E7687B"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-2C2468"></a>
  <a href="https://github.com/sponsors/amansingh909"><img alt="Sponsor on GitHub" src="https://img.shields.io/github/sponsors/amansingh909?label=Sponsor&logo=githubsponsors&color=FFB46C"></a>
</p>

Wallpapr plays animated wallpapers behind your windows on the [COSMIC](https://system76.com/cosmic) desktop. It reads the Wallpaper Engine scene files you already have, so the wallpapers you own on Steam keep working on Linux.

It is written in Rust and built to stay out of the way. A scene playing on a 1080p screen uses about 2.5% of one CPU core, and a screen hidden behind your windows costs nothing at all.

<p align="center">
  <img src="docs/screenshots/live.webp" alt="A rainy night scene playing in Wallpapr: rain and exhaust smoke moving around a parked car" width="720">
  <br>
  <sub>Scene: <a href="https://steamcommunity.com/sharedfiles/filedetails/?id=2055397595">Nissan GTR35</a> by porok on the Steam Workshop</sub>
</p>

## What it does

- **Plays Wallpaper Engine scenes**: image layers, shader effects and particles (rain, smoke, sparks, fog).
- **Pauses when nobody can see it.** Each screen pauses on its own when a window is fullscreen or maximized, or when windows hide most of it. It can also pause the screen you are not working on. Each rule can be set to keep running, pause, or stop and free the memory.
- **Goes easy on your battery.** On battery it switches to a saver mode (lower frame rate, resolution and particle count), or pauses, or stops: your choice. It can also pause below a charge level you pick.
- **Draws each screen at its own size**, on the built-in graphics. It never wakes a separate NVIDIA card unless you ask it to.
- **A small app** to browse your wallpapers, play one on all screens or just one, change each wallpaper's own options and particle sizes, save them as presets, and change every setting.
- **An icon in the top panel** to pause everything, see what each screen plays, open the app or stop Wallpapr.
- **A command line**, `wallpapr`, for scripts and keyboard shortcuts.
- **Finds your wallpapers by itself**: your Steam Workshop downloads and Wallpaper Engine's sample scenes, plus any folders you add.

## Screenshots

| Your wallpapers | Settings |
|---|---|
| <img src="docs/screenshots/wallpapers.png" alt="The Wallpapers page: the GT-R scene selected, next to three painted wallpapers" width="460"> | <img src="docs/screenshots/settings.png" alt="The Settings page: when wallpapers pause, battery and quality" width="460"> |

## What plays today

| Wallpaper | Status |
|---|---|
| The three scenes that come with Wallpapr | Play, with no Wallpaper Engine files needed. |
| Wallpaper Engine scenes: images, effects, particles | Plays |
| Scene sound and music | Not yet. The scene plays silently. |
| Text layers (clocks and the like) and scene scripts | Not yet. Text layers are left out, and values a script drives keep their starting value. |
| Particles that spawn other particles | Not yet. Those parts are left out. |
| Mouse parallax and camera movement | Not yet. Those scenes hold still. |
| 3D scenes (models, skyboxes) | Not yet. Scenes built mostly from 3D models do not load. |
| Video, web and application wallpapers | Not yet. Application wallpapers are Windows programs, so they never will. |

Each release is checked against 19 scenes: Wallpaper Engine's 16 samples and three Workshop wallpapers. Today 7 play completely, 8 play with some of the parts above left out, and 4 full 3D scenes do not load yet.

## What you need

- **The COSMIC desktop**, for example Pop!_OS 24.04. Wallpapr is built and tested there. Other Wayland desktops with the layer-shell protocol may work, without the pause rules that rely on COSMIC.
- **Graphics with OpenGL ES 3** through Mesa: any recent Intel or AMD graphics. Tested on Intel.
- **Nothing else for the scenes that come with Wallpapr.** Three original scenes are installed with it and drawn live at your screen's own size, so they stay sharp on any screen: *Dusk hills* (mist drifting between hills at sunset), *Silk* (glowing ribbons rippling on deep purple) and *Aurora* (northern lights swaying over mountains and a lake).
- **Wallpaper Engine's files, for Wallpaper Engine wallpapers.** Wallpapr does not include any Wallpaper Engine files. To play Workshop wallpapers it needs the `assets` folder from your own copy, and it plays the Workshop wallpapers Steam downloads for you. See [First run](#first-run).

## Install

### Pop!_OS, Ubuntu and other Debian-based systems

Download the `.deb` from the [latest release](https://github.com/amansingh909/wallpapr/releases/latest), then:

```sh
sudo apt install ./wallpapr_0.1.0-1_amd64.deb
```

### Other distributions

The download needs glibc 2.39 and GTK 4.14 or newer, as in Ubuntu 24.04 and its relatives. Download `wallpapr-0.1.0-x86_64-linux.tar.gz` from the [latest release](https://github.com/amansingh909/wallpapr/releases/latest), then:

```sh
tar xf wallpapr-0.1.0-x86_64-linux.tar.gz
cd wallpapr-0.1.0-x86_64-linux
./install.sh                  # for you only, into ~/.local
# or: sudo ./install.sh --prefix /usr/local
```

`./uninstall.sh` removes exactly what `install.sh` added.

### From source

You need Rust 1.88 or newer ([rustup](https://rustup.rs)) and the GTK 4 and Wayland development files:

```sh
sudo apt install build-essential pkg-config libgtk-4-dev libwayland-dev
git clone https://github.com/amansingh909/wallpapr.git
cd wallpapr
cargo build --release
./scripts/install.sh
```

Every download has a `SHA256SUMS` file next to it on the release page.

### Uninstall

Turn off **Start Wallpapr when you log in** in Settings first. Then remove the package with `sudo apt remove wallpapr`, or run `./uninstall.sh` from the download (with the same `--prefix` you installed with). Your settings stay in `~/.config/wallpapr`.

## First run

Dusk hills, Silk and Aurora are ready to play right after installing; open Wallpapr, pick one and press **Apply**. For Wallpaper Engine wallpapers:

1. **Get Wallpaper Engine's files.** Wallpaper Engine is a Windows app sold on Steam. To get its files on Linux, open its page in your Steam library, turn on Steam Play for it (Properties, Compatibility) and install it. You do not need to run it. Wallpapr finds the `assets` folder in Steam's usual places; if yours is elsewhere, choose it in Settings.
2. **Get some wallpapers.** Subscribe to scene wallpapers on the [Steam Workshop](https://steamcommunity.com/app/431960/workshop/). Steam downloads them, and Wallpapr lists them on its own. Wallpaper Engine's sample scenes are listed too. You can add other folders in Settings.
3. **Open Wallpapr** from your app launcher, pick a wallpaper and press **Apply**.
4. To start Wallpapr every time you log in, turn on **Start Wallpapr when you log in** in Settings.

## Using Wallpapr

**The app** has three pages. *Wallpapers* shows your library; select one to choose its screens, its own options (the colors, switches and sliders its creator made, only the ones Wallpapr can draw), its particle speed and size, and the size of each particle effect, such as the rain or the smoke, then press Apply. Save the panel's values as a named preset to switch between looks; *Creator's default* always brings back the original. Picking another wallpaper or closing the window with changes not applied asks first. *Settings* holds every option; your changes wait in a bar at the bottom until you press Apply or Discard, and closing the window asks about any you left. The mouse wheel scrolls the pages and never moves a slider. The window opens at the size you left it. *About* has the version, links and credits. Closing the window leaves your wallpapers playing.

**The top panel icon** opens a menu: pause or resume every screen, see what each screen plays, open the app, or stop Wallpapr. You can hide it in Settings.

**The command line:**

| Command | What it does |
|---|---|
| `wallpapr status` | Each screen, its wallpaper, and whether it is showing, paused or stopped, and why |
| `wallpapr set <wallpaper> [--screen <name>]` | Play a wallpaper, by folder, folder name or title |
| `wallpapr clear [--screen <name>]` | Stop showing wallpapers; COSMIC's own background shows again |
| `wallpapr pause` / `wallpapr resume` | Pause or resume every screen |
| `wallpapr list` | The wallpapers in your library |
| `wallpapr reload` | Read the settings file again |
| `wallpapr snapshot <screen> <file.png>` | Save what a screen shows |
| `wallpapr quit` | Stop the service |

`man wallpapr` has the details.

## Settings

The app's Settings page edits `~/.config/wallpapr/config.toml`. The main choices:

- **When something covers a screen:** what to do (keep running, pause or stop) when a window is fullscreen, when one is maximized, when windows hide most of the screen, when another app is focused on it, and on the screen you are not using. The Wallpapr window itself never counts, so a wallpaper keeps playing while you adjust it.
- **Battery:** keep running, battery saver, pause or stop, and a charge level to pause below.
- **Quality:** frame rate limit, render resolution, particles on or off, and the default particle speed and size.
- **General:** start at login, the top panel icon, the Wallpaper Engine assets folder, your wallpaper folders, and which graphics card to use.

Every setting, with its default, is in [docs/configuration.md](docs/configuration.md).

## How light is it?

Measured on a laptop with Intel UHD Graphics 630, playing the rainy night scene above at 24 frames per second on a 1080p screen:

| | CPU | Memory | GPU |
|---|---|---|---|
| Playing | 2.5% of one core | about 110 MB (62 MB not counting shared system libraries) | 16% busy |
| Paused, stopped or covered | 0% | the same, or freed when stopped | 0% |

Heavier scenes cost more GPU time. A second screen adds its own share, except when it has the same shape and the scene is drawn from photos (like this one): then both screens share one render. Lowering the frame rate or the render resolution in Settings brings GPU use down.

### Next to other players

The same laptop, playing the same scene on two screens at once (1920x1080 and 2560x1440) at 30 frames per second. Each player ran alone, with nothing covering either screen, for one 60-second measurement after a 20-second warm-up:

| Player | GPU | CPU | Memory |
|---|---|---|---|
| Wallpapr | 26% busy | 2.3% of one core | 104 MB |
| [wallpaper-hub](https://github.com/Sunrise-Valley/wallpaper-hub) | 12% busy | 2.5% of one core | 142 MB |
| [kabe](https://github.com/KawaseDev/kabe) | 31% busy | 2.2% of one core | 148 MB |
| [anima](https://github.com/AkerimC/anima) | 64% busy | 3.3% of one core | 163 MB |

Wallpapr used the least memory. wallpaper-hub used the least GPU. The players don't draw this scene exactly alike (wallpaper-hub's rain and glow looked visibly different), so each GPU number is the cost of that player's own picture. Results move by a few points from run to run.

Measured on 2026-12-17 with Wallpapr 0.1.0, kabe at `d78c5a2`, anima at `6162cad` and wallpaper-hub's renderer at `f463727`, built from source. CPU and memory come from `/proc`, and GPU time from the graphics driver's per-process counters.

## Questions

**Do I need to buy Wallpaper Engine?**
Yes. Wallpapr does not include any of Wallpaper Engine's files: scenes need the shaders and textures in your copy's `assets` folder, and Workshop wallpapers come through Steam.

**Is Wallpapr made by the Wallpaper Engine team?**
No. Wallpapr is an independent project and is not affiliated with Wallpaper Engine or its developers. It reads files you already own.

**A wallpaper looks different than it does on Windows.**
Some features are not supported yet; [What plays today](#what-plays-today) lists them. If a scene plays wrong in some other way, please [report it](https://github.com/amansingh909/wallpapr/issues/new/choose) with its Workshop link.

**Does it work on GNOME, KDE or Hyprland?**
Wallpapr is made for COSMIC. GNOME does not support the way it draws behind windows. KDE and wlroots-based desktops support it in principle, but nobody has tested them yet, and the pause rules that depend on COSMIC will not work there.

**Can it use my NVIDIA card?**
By default it renders on the graphics your desktop uses, which keeps a separate NVIDIA card asleep and saves battery. *Graphics card* in Settings lets the NVIDIA driver load; that path is untested.

**Something is wrong. Where do I look?**
`wallpapr status` says what each screen is doing and why. [docs/troubleshooting.md](docs/troubleshooting.md) covers the common problems and where the logs are.

## Roadmap

- Scene sound, text layers and scripts
- Full 3D scenes
- Video, GIF, image and shader wallpapers
- Web wallpapers, as an optional extra
- Flathub, the AUR and other ways to install

## Contributing

Bug reports, wallpapers that play wrong, and pull requests are all welcome. [CONTRIBUTING.md](CONTRIBUTING.md) explains how to build Wallpapr, run its tests and send a change. [docs/architecture.md](docs/architecture.md) is a tour of the code.

## Support Wallpapr

Wallpapr is free and open source, and made in spare time. If it makes your desktop better, you can support it on [GitHub Sponsors](https://github.com/sponsors/amansingh909). Sponsorship gives more time for the roadmap above: new wallpaper types, testing on more hardware, and more ways to install.

<p align="center">
  <a href="https://github.com/sponsors/amansingh909"><img alt="Sponsor Wallpapr on GitHub" src="https://img.shields.io/badge/Sponsor-Wallpapr-E7687B?logo=githubsponsors&logoColor=white&style=for-the-badge"></a>
</p>

Starring the repository and reporting wallpapers that play wrong help too.

## Credits

Wallpapr builds on the work of others. Parts of its scene readers, particle simulator, shader translation and COSMIC support come from [kabe](https://github.com/KawaseDev/kabe), [anima](https://github.com/AkerimC/anima) and [wallpaper-hub](https://github.com/Sunrise-Valley/wallpaper-hub), all MIT licensed, and years of public work in [linux-wallpaperengine](https://github.com/Almamu/linux-wallpaperengine) showed how scenes behave. [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) has the details and licenses.

The icon is an original painting, and so are the night road, aurora and sunset wallpapers in the screenshot. The three scenes that come with Wallpapr (Dusk hills, Silk and Aurora) are original too, drawn by Wallpapr's own shaders. The car scene in the screenshot and the clip is [Nissan GTR35](https://steamcommunity.com/sharedfiles/filedetails/?id=2055397595) by porok, from the Steam Workshop.

## License

Wallpapr is MIT licensed: see [LICENSE](LICENSE). Made by [Aman Singh](https://github.com/amansingh909).

Wallpaper Engine is a product of its own developers. Wallpapr is not affiliated with or endorsed by them, and it does not include or distribute any Wallpaper Engine files.
