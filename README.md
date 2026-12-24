# Lantern Photo

An image editor for Windows with layers, masks and adjustment tools, which opens PSD files. Part of the [Lantern](https://github.com/Bluetwinklez/lantern) apps.

## Install

- **[Lantern](https://github.com/Bluetwinklez/lantern)** installs the app and keeps it up to date.
- **[Lantern Suite setup](https://github.com/Bluetwinklez/lantern-suite)** installs all nine Lantern editors at once.
- **[Releases](https://github.com/Bluetwinklez/lantern-photo/releases)** has `lantern-photo-<version>-windows-x64.msi`. Check it against
  `SHA256SUMS.txt`.

Windows x64 only. The builds are not code-signed, so Windows asks before running them.

The app makes no network requests on its own. The update check is off by default; turn it on in
Preferences › General › Automatically Check for Updates (one request to the GitHub release feed at
launch), or run Help › Check for Updates when you want one.

Native documents are saved as `.lphoto`. Builds up to 0.24.10 cannot open that extension, so
moving to `.lphoto` is one-way for them; the old `.pcraft` files still open here.

JPEG XL export (Save for Web, Quick Export) works, but this build cannot open JPEG XL files, and
the export warns about it.

## Tools

<h4>🧰 71 tools</h4>
Move · Artboard · Rectangular Marquee · Elliptical Marquee · Single Row Marquee · Single Column Marquee · Selection Brush · Lasso · Polygonal Lasso · Magnetic Lasso · Magic Wand · Crop · Perspective Crop · Eyedropper · Color Sampler · Ruler · Note · Count · Brush · Pencil · Color Replacement · Mixer Brush · Eraser · Background Eraser · Magic Eraser · Gradient · Paint Bucket · Horizontal Type · Vertical Type · Horizontal Type Mask · Vertical Type Mask · Hand · Rotate View · Zoom · Spot Healing Brush · Remove · Healing Brush · Patch · Content-Aware Move · Red Eye · Clone Stamp · Pattern Stamp · History Brush · Art History Brush · Blur · Sharpen · Smudge · Adjustment Brush · Dodge · Burn · Sponge · Quick Selection · Object Selection · Pen · Freeform Pen · Curvature Pen · Add Anchor Point · Delete Anchor Point · Convert Point · Path Selection · Direct Selection · Rectangle · Ellipse · Triangle · Polygon · Star · Line · Custom Shape · Slice · Slice Select · Frame

## Command line and automation

`lantern-photo-cli` runs the same engine without the window: [MCP server](docs/mcp.md).

## Building from source

Rust 1.95 or newer (the pinned toolchain is in `rust-toolchain.toml`). From the repository root:

```powershell
cargo run -p lantern-photo                               # start the app
cargo test --workspace --exclude xtask --exclude lantern-photo-web
./packaging/windows/package.ps1 -Arch x64                # build the MSI (needs WiX 5.0.2)
```

Release builds also use the `lantern-fonts` and `lantern-i18n` repositories. The exact revisions and variables are in
[`.github/workflows/lantern.yml`](.github/workflows/lantern.yml). A push to `main` runs the tests and publishes a release when
the version in `Cargo.toml` is new. More: [architecture](docs/architecture.md), [file formats](docs/file-format-parity.md),
[known gaps](docs/gaps.md).

## Origin and licence

This is a modified version of an open-source project, licensed MIT OR Apache-2.0
(`LICENSE-MIT`, `LICENSE-APACHE`). The original copyright and third-party notices are kept in
`NOTICE`, `ATTRIBUTION.md` and `contributors/`; `NOTICE` describes what was changed.
Lantern is not affiliated with or endorsed by the original authors.

Shared code: [lantern-libs](https://github.com/LanternSuite/lantern-libs), which also holds the
script that produces this tree from an upstream release (`rename/`).
