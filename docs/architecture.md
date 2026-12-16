# How Wallpapr works

Wallpapr is three programs in one Cargo workspace:

- **`wallpaprd`**, the service. It draws the wallpapers, decides when each screen plays, pauses or stops, and owns the top panel icon. It keeps running when the app closes.
- **`wallpapr-app`**, the GTK 4 window. It only talks to the service.
- **`wallpapr`**, the command line. It also only talks to the service.

The app and the command line send one JSON request per connection over a Unix socket at `$XDG_RUNTIME_DIR/wallpapr.sock`, and get one JSON reply.

```
 wallpapr-app ──┐                      ┌── background surface, eDP-1
                ├── wallpapr.sock ──> wallpaprd ──┼── background surface, HDMI-A-2
 wallpapr ──────┘                      └── icon in the top panel
```

## The crates

| Crate | What it does |
|---|---|
| `wallpapr-formats` | Reads Wallpaper Engine's files: `project.json`, `scene.pkg` archives, `scene.json`, models, materials, effects, particle systems and `.tex` textures. A small virtual file system looks in the wallpaper first, then the assets folder. |
| `wallpapr-shader` | Translates Wallpaper Engine's shaders (an HLSL-flavored GLSL with `#include`s and combos) to GLSL ES 3.00. |
| `wallpapr-render` | Draws scenes offscreen with OpenGL ES 3 through EGL: image layers, effect passes and particles, fitted to the scene's camera. Also picks the GPU (built-in graphics first) and presents frames to a window. |
| `wallpapr-wayland` | The desktop side: a background layer surface per screen with an EGL window, frame pacing, fractional scaling, and COSMIC's reports of which windows overlap a surface and which are fullscreen, maximized or focused. |
| `wallpapr-ipc` | The socket messages and the `Settings` type, shared by all three programs. |
| `wallpaprd` | The service: settings and state files, the library, the pause and stop rules, power, scheduling frames, the loaded scenes, and the tray. |
| `wallpapr-cli` | The `wallpapr` command. |
| `wallpapr-app` | The window: the Wallpapers, Settings and About pages. |
| `wallpapr-verify` | A developer tool that renders scenes offscreen, compares them with reference images, and times frames. |
| `wallpapr-testdata` | Finds the test wallpapers and assets for the tests. |

## Inside the service

The service runs one [calloop](https://github.com/Smithay/calloop) event loop. Its sources are the Wayland connection, the socket, a timer for frames, SIGTERM and SIGINT, kernel power events and the tray menu's clicks. The loop sleeps until one of them has something, so a fully paused Wallpapr does no work.

Each pass of the loop:

1. **Decide per screen.** `policy::decide` takes what the screen knows (a window fullscreen or maximized on it, how much of it is covered, where the focus is), the power state and the settings, and returns run, pause or stop with a reason. The strongest rule wins.
2. **Group screens.** Screens that show the same wallpaper at the same size share one render (`schedule::group`). A stopped screen drops its render and shows COSMIC's background; its surface stays, so Wallpapr still hears when it is uncovered.
3. **Draw what is due.** Each render draws its next frame at the frame rate limit and presents it to the screens in its group.
4. **Update the tray** if what its menu shows has changed.

The scene renderer (`wallpapr-render::SceneRenderer`) draws a scene's objects in order: each image layer renders into its own texture, runs its effect passes, and is composited with its blend mode; particle systems simulate on the CPU and draw as one batch of quads with Wallpaper Engine's own particle shader; the result lands on a canvas the size of the scene's camera, which is then fitted to the screen.

## Rules worth knowing

- **Built-in graphics first.** `pick_device` prefers the GPU that drives the desktop, and the NVIDIA driver is kept from loading unless the `gpu` setting allows it, so a separate card can stay asleep.
- **Window handles are kept a little after a window closes.** COSMIC can still name a closed window in an overlap report; destroying its handle first would make the Wayland library drop the connection (see `wallpapr-wayland/src/closing.rs`).
- **Children start clean.** Programs the service starts get no blocked signals (`process::spawn_clean`).
- **Nothing from Wallpaper Engine is in the repository.** Shaders, textures and scenes come from the user's own copy at run time.

## Tests

`cargo test --workspace` runs everything that needs neither a GPU nor Wallpaper Engine's files. Tests that do need them skip unless the environment provides them; [CONTRIBUTING.md](../CONTRIBUTING.md) explains how to turn them on, and how to run the live tests against your desktop.
