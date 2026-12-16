# Third-party notices

Wallpapr ports some code from the MIT-licensed projects below. Each ported
file starts with a line naming its source file and commit. The source files
taken from each project are listed under it, followed by that project's
license.

## kabe

Source: https://github.com/KawaseDev/kabe at commit d78c5a24f6402e97c272bf77e9a27fe8292a6ddd

Files taken:

- crates/wpe-core/src/lib.rs (vector parsing and path helpers) -> crates/wallpapr-formats/src/util.rs
- crates/wpe-core/src/props.rs -> crates/wallpapr-formats/src/props.rs
- crates/wpe-core/src/project.rs -> crates/wallpapr-formats/src/project.rs
- crates/wpe-core/src/vfs.rs -> crates/wallpapr-formats/src/pkg.rs and vfs.rs
- crates/wpe-formats/src/tex.rs -> crates/wallpapr-formats/src/tex.rs
- crates/wpe-formats/src/scene.rs -> crates/wallpapr-formats/src/value.rs and scene.rs
- crates/wpe-formats/src/material.rs -> crates/wallpapr-formats/src/material.rs
- crates/wpe-formats/src/particle.rs -> crates/wallpapr-formats/src/particle.rs
- crates/wpe-particles/src/sim.rs -> crates/wallpapr-render/src/particles/system.rs
- crates/wpe-particles/src/noise.rs -> crates/wallpapr-render/src/particles/noise.rs

```
MIT License

Copyright (c) 2026 KawaseDev

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## anima

Source: https://github.com/AkerimC/anima at commit 6162cad3a4be0fdafeaa5c470a25469271b5d95a

Files taken:

- src/pkg.rs (the RG88 and R8 channel mapping) -> crates/wallpapr-formats/src/tex.rs
- src/render/we_particle.rs (default values for missing particle fields) -> crates/wallpapr-formats/src/particle.rs
- src/render/we_effect.rs (shader prelude, include expansion, preprocessing, type fixes, varying and uniform reconciliation, combo and uniform parsing, and 10 tests) -> crates/wallpapr-shader/src/
- src/render/gl.rs (Program) -> crates/wallpapr-render/src/gl/program.rs
- src/render/we_effect.rs (Canvas and the quad layout) -> crates/wallpapr-render/src/gl/canvas.rs and quad.rs
- src/render/scene.rs (local transform order, parent chains, default origin, alignment) -> crates/wallpapr-render/src/transform.rs
- src/render/we_effect.rs (engine uniform names and values, constant lookup rules, built-in util textures) -> crates/wallpapr-render/src/material.rs and textures.rs
- src/render/we_effect.rs (EffectInstance and EffectPass: pass chaining, named buffers, binds, layer composite reads) and src/render/scene.rs (layer effect canvas sizing and layer projection inverse) -> crates/wallpapr-render/src/effect.rs and scene.rs
- src/render/we_particle.rs (particle spec parser, simulator, packer and its 7 tests) -> crates/wallpapr-render/src/particles/sim.rs
- src/render/scene.rs (JSON value helpers, Affine, particle shader and buffers) -> crates/wallpapr-render/src/particles/json.rs and draw.rs

```
MIT License

Copyright (c) 2026 AkerimC

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## wallpaper-hub

Source: https://github.com/Sunrise-Valley/wallpaper-hub at commit f4637274af6a0bc76156293f5eb13a96c0a1b781

Files taken: none yet.

```
MIT License

Copyright (c) 2026 Sunrise-Valley

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## COSMIC protocols

- Source: https://github.com/pop-os/cosmic-protocols at 7410f60f26c711ee4b69e42453cb913fbfeb1922
- unstable/cosmic-overlap-notify-unstable-v1.xml -> crates/wallpapr-wayland/protocols/cosmic-overlap-notify-unstable-v1.xml (unchanged; Wallpapr generates its client bindings from it)

Its notice, as it appears in the file:

```
Copytight © 2024 Victoria Brekenfeld

Permission to use, copy, modify, distribute, and sell this
software and its documentation for any purpose is hereby granted
without fee, provided that the above copyright notice appear in
all copies and that both that copyright notice and this permission
notice appear in supporting documentation, and that the name of
the copyright holders not be used in advertising or publicity
pertaining to distribution of the software without specific,
written prior permission.  The copyright holders make no
representations about the suitability of this software for any
purpose.  It is provided "as is" without express or implied
warranty.

THE COPYRIGHT HOLDERS DISCLAIM ALL WARRANTIES WITH REGARD TO THIS
SOFTWARE, INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND
FITNESS, IN NO EVENT SHALL THE COPYRIGHT HOLDERS BE LIABLE FOR ANY
SPECIAL, INDIRECT OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN
AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF
THIS SOFTWARE.
```
