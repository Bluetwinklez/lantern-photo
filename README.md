# Lantern Photo

An image editor for Windows with layers, masks and adjustment tools, which opens PSD files. Part of the [Lantern](https://github.com/Bluetwinklez/lantern) apps.

Download the installer from [Releases](https://github.com/Bluetwinklez/lantern-photo/releases) and check it against `SHA256SUMS.txt`.
The builds are not code-signed, so Windows asks before running them.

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

## Origin and licence

This is a modified version of an open-source project, licensed MIT OR Apache-2.0
(`LICENSE-MIT`, `LICENSE-APACHE`). The original copyright and third-party notices are kept in
`NOTICE`, `ATTRIBUTION.md` and `contributors/`; `NOTICE` describes what was changed.
Lantern is not affiliated with or endorsed by the original authors.

Shared code: [lantern-libs](https://github.com/LanternSuite/lantern-libs), which also holds the
script that produces this tree from an upstream release (`rename/`).
