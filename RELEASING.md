# Releasing Wallpapr

Releases are built by GitHub Actions from a version tag. The workflow makes a draft release; nothing is public until it is published by hand.

1. **Pick the version** (Semantic Versioning) and set it in the workspace `Cargo.toml`, under `[workspace.package]`.
2. **Update the files that carry the version.** `cargo test -p wallpaprd --test release_files` fails until all of them agree:
   - `CHANGELOG.md`: move the Unreleased entries under a new `## [X.Y.Z] - YYYY-MM-DD` heading and update the links at the bottom.
   - `dist/io.github.amansingh909.Wallpapr.metainfo.xml`: add a `<release version="X.Y.Z" date="YYYY-MM-DD">` entry at the top of `<releases>`.
   - `dist/deb/changelog`: add an entry for `X.Y.Z-1` at the top.
   - `dist/man/*.1`: the `Wallpapr X.Y.Z` in each `.TH` line.
3. **Check it locally:** `cargo test --workspace`, `scripts/build-deb.sh`, `lintian target/debian/*.deb`, and `scripts/make-tarball.sh`. Run `cargo run -p wallpapr-verify --release -- batch` over the 19 test scenes and update the counts under "What plays today" in the README.
4. **Commit, tag and push:**

   ```sh
   git commit -am "Release X.Y.Z"
   git tag -a vX.Y.Z -m "Wallpapr X.Y.Z"
   git push origin main vX.Y.Z
   ```

5. **Publish.** The Release workflow builds the `.deb`, the tarball and `SHA256SUMS`, and drafts a GitHub release with the changelog section as notes. Read the draft, check the files, then publish it.
