# Dost on Linux

The Linux app is the same program as the Windows app: the same bird, agent, voice, settings and questions. Only the hands are different.

## What you need

- An **X11 session** on a 64-bit PC. Ubuntu and Fedora start Wayland at first. On the login screen of Ubuntu, click the gear and choose "Ubuntu on Xorg". On Wayland, Dost starts and talks, but it cannot use other programs, and it says so.
- Ubuntu 24.04 or a system that is as new. An older one has older system libraries, and the app does not start there.
- A desktop with the accessibility bus (AT-SPI), as GNOME, KDE, Xfce, Cinnamon and MATE have it.

## Install

- `Dost-<version>-linux-x86_64.deb`: `sudo apt install ./Dost-<version>-linux-x86_64.deb`
- `Dost-<version>-linux-x86_64.AppImage`: `chmod +x` the file and start it.

Start Dost before your browser. Chromium, Electron and Qt programs show their contents to other programs only when the accessibility switch was on at their start, and Dost turns it on. Dost tells you when a browser needs a restart.

## What differs from Windows

| Part | Windows | Linux |
|---|---|---|
| Reads programs | UI Automation | AT-SPI 2 (`linux/atspi.rs`) |
| Windows, displays | Win32 | The X server and the window manager (`linux/native.rs`) |
| Mouse and keys | `SendInput` | XTEST (`linux/input.rs`). A letter that no key has gets a free key for a moment |
| Hears that the user takes over | Hooks | Raw events of XInput 2 (`linux/hook.rs`) |
| Runs commands | PowerShell | bash, with its own short list of commands that only look |
| A stop of a command | Job object | Process group |
| "Type in open terminals" | Terminals and Registry Editor | Terminals. `dconf-editor` stays closed for Dost |
| API key and GitHub token | Encrypted by Windows | **Not encrypted.** A file in `~/.config/Dost` that only your user can read |
| Dost's windows in a picture | The system keeps them out | They become invisible for about a tenth of a second |

## Limits

- No Wayland. There, a program may not see other windows or move the mouse.
- GTK programs on a display with a scale of 200 % can report wrong places. Clicks without the mouse still work.
- A program in Python or Java has the name of its interpreter in Dost's view.
- Caps Lock and a second keyboard layout can change the letters that Dost types.

## Build

On Ubuntu 24.04, with [Rust](https://rustup.rs/) and `cargo install tauri-cli`:

```
sudo apt install build-essential pkg-config libssl-dev libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev \
  libpipewire-0.3-dev libclang-dev libdbus-1-dev libgbm-dev libegl-dev libwayland-dev libxcb1-dev libxcb-randr0-dev \
  libxcb-shm0-dev libxdo-dev patchelf file gstreamer1.0-plugins-good
cargo xtask dist
```

The `.deb` and the AppImage are then in `dist/`. They need the system libraries of the computer that built them, or newer ones, so do not build on a newer system than the oldest one that you want.

## Test

```
sudo apt install xvfb openbox xdotool sakura libgtk-3-dev chromium
xvfb-run -a -s "-screen 0 1280x800x24" dbus-run-session -- cargo test -p dost-driver --test linux -- --ignored --test-threads=1
```

The tests start real programs on a screen that nobody sees: a GTK window, Chromium and a terminal. On Ubuntu, `chromium` is a snap and does not start there. Use the browser of Playwright, or Chromium from another source.
