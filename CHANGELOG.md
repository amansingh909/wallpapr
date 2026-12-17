# Changelog

Every release of Wallpapr is recorded here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.0] - 2026-12-17

The first release.

### Added

- Plays Wallpaper Engine scene wallpapers on the COSMIC desktop: image layers, shader effects and particles. Sound, text layers, scripts, mouse parallax and 3D scenes are not supported yet.
- Draws on the built-in graphics and keeps a separate NVIDIA card asleep unless told otherwise. Screens of the same shape share one render when it would look the same on both, as it does for scenes drawn from photos.
- Rules for each screen: keep running, pause or stop when a window is fullscreen or maximized, when windows hide most of the screen, when another app is focused there, and on the screen you are not using. The Wallpapr window never counts for these.
- Battery rules: keep running, battery saver, pause or stop on battery, and a charge level to pause below.
- The Wallpapr app: browse your wallpapers, play one on every screen or one screen, change every setting (changes wait for Apply), and start Wallpapr at login. It remembers its window size.
- Each wallpaper's own options, its particle speed and size, and the size of each of its particle effects, saved per wallpaper and as named presets.
- An icon in the top panel to pause or resume, see what each screen plays, open the app or stop Wallpapr.
- The `wallpapr` command: status, set, clear, pause, resume, list, reload, snapshot and quit.
- Finds Steam Workshop wallpapers and Wallpaper Engine's sample scenes by itself.
- Three original scenes that come with Wallpapr and play without Wallpaper Engine, drawn live at the screen's own size: Dusk hills, Silk and Aurora.
- A `.deb` package, a download for other distributions with an install script, and manual pages.

[Unreleased]: https://github.com/amansingh909/wallpapr/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/amansingh909/wallpapr/releases/tag/v0.1.0
