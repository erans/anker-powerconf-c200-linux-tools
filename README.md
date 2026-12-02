# anker-powerconf-c200-linux

Linux tools for the Anker PowerConf C200 webcam: a graphical settings window and the command-line utility it is built on.

This project reverse engineers the vendor camera controls used by the official Anker app. It is a fork of [erans/anker-powerconf-c200-linux-tools](https://github.com/erans/anker-powerconf-c200-linux-tools), which provides the command-line utility; the fork adds the graphical interface. It is unofficial and not affiliated with Anker.

![The settings window](docs/images/window.png)

## Install

Download a package from the [Releases page](https://github.com/GiacomoGuaresi/anker-powerconf-c200-linux-tools-UI/releases). Packages exist for `amd64` and `arm64`.

Debian, Ubuntu and derivatives:

```sh
sudo apt install ./anker-c200-ui_<version>_amd64.deb
```

Any distribution, as a Flatpak (the runtime comes from Flathub):

```sh
flatpak install --user ./anker-c200-ui-<version>-x86_64.flatpak
flatpak run io.github.giacomoguaresi.AnkerC200
```

The Flatpak keeps its own profiles and settings, under `~/.var/app/io.github.giacomoguaresi.AnkerC200/`. Inside it the command-line tool is `flatpak run --command=anker-powerconf-c200-linux-tools io.github.giacomoguaresi.AnkerC200`.

Any distribution, without installing:

```sh
chmod +x anker-c200-ui-<version>-x86_64.AppImage
./anker-c200-ui-<version>-x86_64.AppImage
```

Any distribution, from the tarball, into `~/.local`:

```sh
tar -xzf anker-powerconf-c200-linux-tools-<version>-linux-amd64.tar.gz
cd anker-powerconf-c200-linux-tools-<version>-linux-amd64
./install.sh              # ./install.sh --uninstall removes it again
```

Then start **Anker PowerConf C200** from the application menu, or run `anker-c200-ui`.

Your user needs access to the camera device. On most desktops this is automatic; otherwise add yourself to the `video` group.

## Graphical interface

- Field of view, zoom, pan and tilt, mirror, picture, exposure, white balance, focus and flicker controls, applied as you move them.
- **Preview** shows the camera video beside the controls. It needs the camera to be free: close other applications that are using it.
- **Profiles** save the current settings under a name. The window shows when the settings differ from the profile in use.
- A **tray icon** stays after the window is closed, with a menu to apply a profile or a field of view. Use *Quit* in that menu to exit.
- The profile in use is applied again when the camera is connected, and at login if you turn on *Start in the tray at login* in the settings.

Things to know about this camera:

- Manual exposure is one way: the camera returns to automatic exposure only when it is unplugged and plugged in again. The window asks before switching.
- Mirror and HDR take effect only while the camera is in use, for example with the preview on.

Command-line options of `anker-c200-ui`:

| Option | Effect |
| --- | --- |
| `--apply <profile>` | Apply a profile and exit, without a window |
| `--profile <profile>` | Open the window and apply a profile |
| `--preview` | Open the window with the video shown |
| `--hidden` | Start in the tray only |
| `--start-at-login <on\|off>` | Turn the start at login on or off and exit |

## Status

Confirmed on an Anker PowerConf C200 with USB VID:PID `291a:3369`.

The current binary is:

```sh
./build/anker-powerconf-c200-linux-tools
```

## Features

- Read and set the vendor FOV presets on Linux
- Access additional vendor-only controls that are not exposed as normal V4L2 controls
- Access standard V4L2/UVC controls through the same CLI

Currently exposed controls:

- `fov`
- `hdr`
- `horizontal_flip`
- `vertical_screen`
- `anti_flicker`
- `brightness`
- `contrast`
- `saturation`
- `hue`
- `white_balance_automatic`
- `gamma`
- `power_line_frequency`
- `white_balance_temperature`
- `sharpness`
- `auto_exposure`
- `exposure_time_absolute`
- `pan_absolute`
- `tilt_absolute`
- `focus_absolute`
- `focus_automatic_continuous`
- `zoom_absolute`

## Reverse Engineering Notes

The C200 uses a UVC Extension Unit for at least some vendor-specific camera controls.

Confirmed FOV control path:

- Unit ID: `0x06`
- Selector: `0x10`
- Linux `GET_INFO`: `0x03`
- Linux `GET_LEN`: `60`

FOV payload layout:

- bytes `0..1`: `0x0100` little-endian when setting
- bytes `2..3`: FOV value as `uint16_le`
- byte `4`: `0x00`

Known FOV presets:

- `65`: narrow
- `78`: medium
- `95`: wide

Other confirmed vendor selectors currently wired into the CLI:

- `0x0a`: `vertical_screen`
- `0x11`: `horizontal_flip`
- `0x12`: `anti_flicker`
- `0x13`: `hdr`

## Releases

Prebuilt packages are published on the GitHub Releases page:

- [GitHub Releases](https://github.com/GiacomoGuaresi/anker-powerconf-c200-linux-tools-UI/releases)

See [Install](#install) above.

## Build

```sh
make
```

Run tests:

```sh
make test
```

Build and run the graphical interface, which lives in `ui/` (Rust and egui) and needs `cargo`:

```sh
make
cd ui && cargo run --release
```

Build the release packages into `dist/`:

```sh
./scripts/package-release.sh v0.1.0 amd64
```

Developer documentation, in Italian, is in [docs/](docs/README.md).

## Usage

List controls:

```sh
./build/anker-powerconf-c200-linux-tools list-controls
```

Read a control:

```sh
./build/anker-powerconf-c200-linux-tools get fov
./build/anker-powerconf-c200-linux-tools get hdr
./build/anker-powerconf-c200-linux-tools get brightness
```

Set a control:

```sh
./build/anker-powerconf-c200-linux-tools set fov narrow
./build/anker-powerconf-c200-linux-tools set fov wide
./build/anker-powerconf-c200-linux-tools set hdr on
./build/anker-powerconf-c200-linux-tools set horizontal_flip off
./build/anker-powerconf-c200-linux-tools set brightness 60
```

Machine-readable output, used by the graphical interface:

```sh
./build/anker-powerconf-c200-linux-tools list-devices
./build/anker-powerconf-c200-linux-tools dump
./build/anker-powerconf-c200-linux-tools --json set brightness 60
```

`dump` prints every control as JSON with its value, range, default, menu choices and whether it is
available and active on the connected camera.

The first connected C200 is used automatically. Use a different device node:

```sh
./build/anker-powerconf-c200-linux-tools --device /dev/video0 get fov
```

Compatibility aliases are also available:

```sh
./build/anker-powerconf-c200-linux-tools get-fov
./build/anker-powerconf-c200-linux-tools set-fov narrow
```

## Notes

- The standard `zoom_absolute` control is separate from the vendor FOV preset control.
- On this machine, `/dev/video0` is the node that accepts the camera extension-unit queries.
- The vendor macOS code uses a 64-byte staging buffer for FOV, but Linux reports the real control length as `60`, and the Linux ioctl path must use the reported length.
