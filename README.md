<div align="center">

<img src="packaging/anker-c200-ui.svg" width="96" alt="">

# Anker PowerConf C200 for Linux

**Camera settings for the Anker PowerConf C200 webcam on Linux:<br>a desktop window, a tray icon and a command-line tool.**

[![Release](https://img.shields.io/github/v/release/GiacomoGuaresi/anker-powerconf-c200-linux-tools-UI)](https://github.com/GiacomoGuaresi/anker-powerconf-c200-linux-tools-UI/releases/latest)
[![Build](https://github.com/GiacomoGuaresi/anker-powerconf-c200-linux-tools-UI/actions/workflows/build.yml/badge.svg)](https://github.com/GiacomoGuaresi/anker-powerconf-c200-linux-tools-UI/actions/workflows/build.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Platform: Linux](https://img.shields.io/badge/platform-Linux-informational)

[Install](#install) · [Features](#features) · [Command line](#command-line) · [Build](#build-from-source) · [Credits](#credits)

<img src="docs/images/window.png" width="640" alt="The settings window">

</div>

Anker ships its camera software for Windows and macOS only. On Linux the C200 works as a normal webcam, but the settings that matter most, such as the field of view and HDR, are out of reach of the usual tools. This project makes them available.

> [!NOTE]
> This is an unofficial community project. It is not affiliated with or endorsed by Anker.

## Features

- **Every camera setting in one window**: field of view (65°, 78°, 95°), zoom, pan and tilt, mirror, brightness, contrast, saturation, sharpness, HDR, exposure, white balance, focus and anti-flicker. Changes apply as you move the controls.
- **Live preview** beside the controls, so you see what you change.
- **Profiles**: save a set of settings under a name and switch between them.
- **Tray icon**: apply a profile or a field of view without opening the window.
- **Automatic restore**: the profile in use is applied again when the camera is plugged in, and at login if you want.
- **Light and dark theme**, following the desktop or chosen by hand.
- **Command-line tool** for scripts, with JSON output.

Tested with the PowerConf C200, USB id `291a:3369`, on KDE Plasma (Wayland).

## Install

Download a package from the [latest release](https://github.com/GiacomoGuaresi/anker-powerconf-c200-linux-tools-UI/releases/latest). Packages exist for `amd64` (x86_64) and `arm64` (aarch64).

<details open>
<summary><b>Debian, Ubuntu and derivatives</b></summary>

```sh
sudo apt install ./anker-c200-ui_<version>_amd64.deb
```

</details>

<details>
<summary><b>Flatpak</b></summary>

```sh
flatpak install --user ./anker-c200-ui-<version>-x86_64.flatpak
flatpak run io.github.giacomoguaresi.AnkerC200
```

The runtime is downloaded from Flathub. The Flatpak keeps its own profiles and settings, separate from the other packages.

</details>

<details>
<summary><b>AppImage</b> (nothing to install)</summary>

```sh
chmod +x anker-c200-ui-<version>-x86_64.AppImage
./anker-c200-ui-<version>-x86_64.AppImage
```

</details>

<details>
<summary><b>Tarball</b> (any distribution, into <code>~/.local</code>)</summary>

```sh
tar -xzf anker-powerconf-c200-linux-tools-<version>-linux-amd64.tar.gz
cd anker-powerconf-c200-linux-tools-<version>-linux-amd64
./install.sh              # ./install.sh --uninstall removes it again
```

</details>

Then start **Anker PowerConf C200** from the application menu, or run `anker-c200-ui`.

Your user needs access to the camera device. On most desktops this is automatic; otherwise add yourself to the `video` group.

## Using it

Closing the window leaves the tray icon running; choose *Quit* in its menu to exit. This and the start at login are in *Settings*.

The window says what is wrong and how to fix it when it cannot reach the camera, asks before a profile replaces unsaved changes, and remembers its size. `Ctrl+S` saves the profile, `Ctrl+P` turns the preview on and off, `Ctrl+,` opens the settings. Errors that happen while only the tray icon is running arrive as desktop notifications.

Three things about this camera are worth knowing:

- **Manual exposure is one way.** The camera goes back to automatic exposure only when it is unplugged and plugged in again. The window asks before switching.
- **Mirror, HDR and anti-flicker** take effect only while the camera is in use, for example with the preview on.
- **The preview needs the camera to be free.** Close other applications that are using it. The other controls work while the camera is in use elsewhere, for example during a call.

The window has a few options for shortcuts and scripts:

| Option | Effect |
| --- | --- |
| `--apply <profile>` | Apply a profile and exit, without a window |
| `--profile <profile>` | Open the window and apply a profile |
| `--preview` | Open the window with the video shown |
| `--hidden` | Start in the tray only |
| `--start-at-login <on\|off>` | Turn the start at login on or off and exit |

## Command line

Every package also installs `anker-powerconf-c200-linux-tools`, the tool the window is built on.

```sh
anker-powerconf-c200-linux-tools list-controls        # what can be changed
anker-powerconf-c200-linux-tools get fov
anker-powerconf-c200-linux-tools set fov wide         # narrow, medium, wide
anker-powerconf-c200-linux-tools set hdr on
anker-powerconf-c200-linux-tools set brightness 60
anker-powerconf-c200-linux-tools dump                 # every control as JSON
```

The first connected C200 is used. Add `--device /dev/videoN` to choose another, and `--json` to get JSON from `set`.

## Build from source

You need a C compiler, `make`, and Rust with `cargo` for the window.

```sh
make                              # the command-line tool, in build/
make test
cd ui && cargo run --release      # the window
```

Release packages are built with `./scripts/package-release.sh <version> <amd64|arm64>` and `./scripts/package-flatpak.sh <version>`.

## How it works

The field of view, HDR, mirror and anti-flicker settings are not standard webcam controls: the camera exposes them through a vendor-specific UVC extension unit, which was worked out by studying the official application. The command-line tool, written in C, sends those requests and the standard V4L2 controls through the same interface. The window, written in Rust with [egui](https://github.com/emilk/egui), drives the tool and reads the video directly from the camera.

Developer documentation is in [docs/](docs/README.md), in Italian: [architecture](docs/architettura.md), [vendor protocol](docs/protocollo-vendor.md), [controls](docs/controlli.md), [build and release](docs/build-e-release.md).

## Contributing

Issues and pull requests are welcome, in particular reports from other hardware revisions of the C200 and from desktops other than KDE Plasma. When you report a problem, include the output of `anker-powerconf-c200-linux-tools dump`.

## Credits

This project is a fork of [erans/anker-powerconf-c200-linux-tools](https://github.com/erans/anker-powerconf-c200-linux-tools) by Eran Sandler, who reverse engineered the camera's vendor controls and wrote the command-line tool. The fork adds the graphical interface, profiles, the tray icon and the packages.

## License

[MIT](LICENSE). Anker and PowerConf are trademarks of their owner, used here only to name the hardware this software works with.
