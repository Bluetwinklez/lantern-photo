---
title: Install Lantern Photo
description: Download Lantern Photo for Windows 10 or 11, macOS or Linux from github.com/Bluetwinklez/lantern or GitHub, or install it with Lantern.
order: 10
verified: 0.8.2
---

The easiest way is the [Lantern Photo page on github.com/Bluetwinklez/lantern](https://github.com/Bluetwinklez/lantern-photo). You can also install it with [Lantern](https://github.com/Bluetwinklez/lantern), which lists Lantern Photo. For a specific build or file format, take it from the [latest release](https://github.com/Bluetwinklez/lantern-photo/releases/latest) on GitHub. In the file names below, `<version>` stands for the version number, for example `0.8.2`.

## Windows

Lantern Photo needs Windows 10 or later. On Windows 7 and 8 the installer stops with "Lantern Photo needs Windows 10 or later."

1. Open the [latest release](https://github.com/Bluetwinklez/lantern-photo/releases/latest).
2. Download `lantern-photo-<version>-windows-x64.msi`. It fits most PCs (64-bit Intel and AMD).
3. Run the file and follow the installer.

To run without installing, download `lantern-photo-<version>-windows-x64-portable.zip` instead and unzip it.

| Your PC                            | Installer                                | Portable                                          |
|------------------------------------|------------------------------------------|---------------------------------------------------|
| 64-bit Intel or AMD                | `lantern-photo-<version>-windows-x64.msi`   | `lantern-photo-<version>-windows-x64-portable.zip`   |
| Arm (Snapdragon and other Arm PCs) | `lantern-photo-<version>-windows-arm64.msi` | `lantern-photo-<version>-windows-arm64-portable.zip` |
| 32-bit                             | `lantern-photo-<version>-windows-x86.msi`   | `lantern-photo-<version>-windows-x86-portable.zip`   |

The installers and executables are code-signed.

## macOS

1. Download `lantern-photo-<version>-macos-universal.dmg`. It works on Apple silicon and Intel Macs, and is signed and notarized by Apple.
2. Open it and drag Lantern Photo to Applications.

## Linux

Pick one file from the release. Use `x86_64` for Intel and AMD, or `aarch64` for Arm.

| Format              | File                                         | Notes                                                                              |
|---------------------|----------------------------------------------|------------------------------------------------------------------------------------|
| AppImage            | `lantern-photo-<version>-linux-x86_64.AppImage` | Runs anywhere and needs no install.                                                |
| Debian and Ubuntu   | `lantern-photo-<version>-linux-x86_64.deb`      |                                                                                    |
| Fedora and openSUSE | `lantern-photo-<version>-linux-x86_64.rpm`      |                                                                                    |
| Flatpak             | `lantern-photo-<version>-linux-x86_64.flatpak`  | Run `flatpak install --user <file>`, then `flatpak run io.github.bluetwinklez.lantern-photo`. |
| Tarball             | `lantern-photo-<version>-linux-x86_64.tar.gz`   | Unpack it anywhere.                                                                |

The first time you run the AppImage, it adds its icon and menu entry under `~/.local/share`. Set `LANTERN_PHOTO_NO_DESKTOP_INTEGRATION=1` to skip that. For RISC-V, take the `riscv64` file: `lantern-photo-<version>-linux-riscv64.tar.gz`, `.deb` or `.rpm`. The RISC-V tarball needs glibc 2.39 or newer.

On a Wayland session, files dropped on the Lantern Photo window do not open yet. Use **File › Open…** instead, or copy the image in your file manager and paste it with Ctrl+V. To drag and drop, start Lantern Photo under XWayland with `WAYLAND_DISPLAY= lantern-photo`. Lantern Photo shows the right command for your install in a notice until you dismiss it.

## FreeBSD and the web

FreeBSD 15.1 or later (x86_64) has a prebuilt tarball, `lantern-photo-<version>-freebsd-x86_64.tar.gz`, laid out like `/usr/local`. The web version comes as `lantern-photo-web-<version>.zip`, a static site you host on any web server. It runs in a modern browser.

## Check your download

`SHA256SUMS.txt` on the release lists a checksum for every file.

## Next step

Open an image: [Open and save files](../guides/open-and-save-files.md).
