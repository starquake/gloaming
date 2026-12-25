# Releasing

## Checklist

1. Bump `version` in `Cargo.toml` (`[workspace.package]`) and run
   `cargo build` so `Cargo.lock` follows.
2. Add a `<release version="X.Y.Z" date="…">` entry with the release notes
   at the top of `<releases>` in
   `app/data/io.github.starquake.Gloaming.metainfo.xml`.
   `tools/release-notes.py X.Y.Z` shows them as they will appear on GitHub.
3. Commit on a branch, open a pull request and merge it: nothing is
   pushed to main directly (CLAUDE.md).
4. Tag the merged commit on main and push the tag:
   `git tag vX.Y.Z origin/main && git push origin vX.Y.Z`.
5. The Release workflow checks that the tag is `v` + the version in
   `Cargo.toml` and that the metainfo has notes for it, runs all of CI, and
   creates the GitHub release with the notes and
   `gloaming-X.Y.Z-x86_64.flatpak` attached. That bundle is unsigned and
   does not update itself; the notes say so and point to the install page.
6. On the machine with the signing key, publish the signed repository that
   installs update from:

   ```sh
   flatpak/publish.sh https://starquake.github.io/gloaming
   flatpak/deploy-pages.sh
   ```

CI never signs anything and never touches GitHub Pages; step 6 is the only
way a build reaches people who installed from the install page.

## What CI checks

`.github/workflows/ci.yml` runs on every push to main and every pull
request, and as part of a release:

- **linux / checks**: in an image built from `.devcontainer/Dockerfile` (the
  golden pictures need its cairo): `cargo fmt --all --check`,
  `cargo clippy --all-targets -- -D warnings`, the same lints for the
  macOS code (`tools/lint-macos`), `cargo test --workspace`
  (without the tests marked slow) and `tools/release-notes.py --self-test`,
  which also fails when the version in `Cargo.toml` has no release notes.
- **linux / e2e**: the end-to-end tests (`e2e/run.py`, docs/e2e.md) in the
  same image. The runner has no GPU, so Mutter and GTK render with Mesa's
  software renderer; the set takes about three minutes that way.
- **linux / flatpak**: `flatpak-builder` on
  `flatpak/io.github.starquake.Gloaming.yml`, and an unsigned bundle.
- **macos / checks**: on a Mac, with cairo from Homebrew: Clippy and the
  tests for every crate but `app` (which needs GTK). This is the only job
  that compiles the code written for macOS alone.
- **macos / app**: `mac/build.sh --standalone`, a check that the
  application loads nothing from Homebrew any more, and the application
  as a zip file.

## Where the builds are

- Every CI run: the bundle is the artifact `gloaming-x86_64.flatpak` on the
  run's page (Actions tab). When end-to-end tests fail, `e2e-evidence` holds
  `out/e2e/` (screenshots, logs, the accessibility tree).
  The macOS application is the artifact `gloaming-macos-arm64` (Apple
  silicon). It is signed for the runner only: macOS refuses to open it
  until it is allowed in System Settings, Privacy & Security.
- Every release: the bundle is attached to the release on the Releases page.
- Installs with updates: https://starquake.github.io/gloaming/, published by
  step 6.

## Windows and macOS

The jobs are named per platform. The Windows port (issue #1) adds its own
jobs to `ci.yml` beside the others (`windows-checks` and a packaging
job), and `release.yml` downloads its build and attaches it in its
`release` job, next to the Flatpak bundle.

The macOS application is experimental. It is built for every run but not
attached to a release: that needs a Developer ID and Apple's notary service
(docs/macos.md).
