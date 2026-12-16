# Security

## Supported versions

Security fixes go into the latest release. Please update before reporting.

## Reporting a vulnerability

Please report security problems privately, not in a public issue: use GitHub's [private vulnerability reporting](https://github.com/amansingh909/wallpapr/security/advisories/new) for this repository.

Helpful details: what an attacker could do, the steps or the file that triggers it, and the Wallpapr version (`wallpapr --version`).

You will get an answer within a week. Once a fix is released, the report can be published with credit to you, if you like.

## What counts

Wallpapr reads wallpaper files that come from the internet, so these matter most:

- a wallpaper file (`project.json`, `scene.pkg`, a texture, a shader, a model) that crashes Wallpapr, makes it use unbounded memory or time, or reads or writes files outside the wallpaper and the Wallpaper Engine assets folder
- a way for another user on the same computer to control your Wallpapr through its socket
- anything in the release downloads or the build that runs code you did not ask for
