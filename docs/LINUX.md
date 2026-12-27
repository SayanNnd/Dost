# Dost on Linux

**State on 27 Dec 2026: builds, and the 15 driver tests pass on GitHub with X11. Nobody has tried the app on a real desktop, and nothing was tried on Wayland.**

The Linux app is the same program as the Windows app: the same bird, agent, voice, settings and questions. Only the hands are different.

## What you need

- A **Wayland** or an X11 session on a 64-bit PC. On Wayland the desktop needs the portals "RemoteDesktop" and "ScreenCast". GNOME and KDE have them. Sway and Hyprland do not have the first one, so Dost can only read and click items there.
- XWayland, which GNOME and KDE start by themselves. Dost's own windows use it, because a window of Wayland cannot choose its place or stay in front.
- Ubuntu 24.04 or a system that is as new. An older one has older system libraries, and the app does not start there.
- A desktop with the accessibility bus (AT-SPI), as GNOME, KDE, Xfce, Cinnamon and MATE have it.

## Install

- `Dost-<version>-linux-x86_64.deb`: `sudo apt install ./Dost-<version>-linux-x86_64.deb`
- `Dost-<version>-linux-x86_64.AppImage`: `chmod +x` the file and start it.

Start Dost before your browser. Chromium, Electron and Qt programs show their contents to other programs only when the accessibility switch was on at their start, and Dost turns it on. Dost tells you when a browser needs a restart.

## On Wayland

Wayland does not let a program see other windows, move the mouse or hear the keyboard. This is what Dost does:

1. **Permission.** At the first task the desktop asks if Dost can control the computer. Allow it, and share the display. Dost keeps the permission in `~/.config/Dost/wayland-permission`, so the question comes one time. The first picture of the screen can ask once more.
2. **Reading and clicking items** goes through the accessibility bus and needs no permission.
3. **Places.** A window does not know where it is on the screen. So during a task Dost makes the window fill the screen, and then its place is known. A window that stays small, such as a dialog, works with items and keys, but not with the mouse.
4. **Another window.** Dost brings it to the front with Alt+Esc (Alt+Tab on KDE), as you do. You can see that.
5. **Hindi and other letters** that the keyboard does not have go through the clipboard, where a program does not take text directly. Then your copied text comes back. A copied picture does not.
6. **The shortcut** comes from the desktop. GNOME can do this from version 48. On an older one, such as Ubuntu 24.04, open Settings, Keyboard, Custom Shortcuts, and make one for the command `Dost --talk`. Holding to talk and dictation do not work with it.
7. **Taking over.** Dost cannot hear your mouse or keyboard. A click does **not** pause Dost there. It pauses when you go to another window. To stop at once, use the shortcut or the button at the bird.

Programs that Dost opens itself use XWayland when they can, because their place is always known. On a display with a scale they can look less sharp.

## What differs from Windows

| Part | Windows | Linux |
|---|---|---|
| Reads programs | UI Automation | AT-SPI 2 (`linux/atspi.rs`) |
| Windows, displays | Win32 | The X server (`linux/native.rs`), and on Wayland the accessibility bus (`linux/wayland.rs`) |
| Mouse and keys | `SendInput` | XTEST (`linux/input.rs`). A letter that no key has gets a free key for a moment. On Wayland the portal (`linux/portal.rs`) |
| Hears that the user takes over | Hooks | Raw events of XInput 2 (`linux/hook.rs`). On Wayland only a change of the window |
| Runs commands | PowerShell | bash, with its own short list of commands that only look |
| A stop of a command | Job object | Process group |
| "Type in open terminals" | Terminals and Registry Editor | Terminals. `dconf-editor` stays closed for Dost |
| API key and GitHub token | Encrypted by Windows | **Not encrypted.** A file in `~/.config/Dost` that only your user can read |
| Dost's windows in a picture | The system keeps them out | They become invisible for about a tenth of a second |

## Limits

- Everything under "On Wayland".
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
sudo apt install xvfb openbox xdotool sakura libgtk-3-dev libgtk-3-bin chromium
xvfb-run -a -s "-screen 0 1280x800x24" dbus-run-session -- cargo test -p dost-driver --test linux -- --ignored --test-threads=1
```

These tests are for X11. There is no automatic test for Wayland, because a person has to answer the questions of the desktop.

The tests start real programs on a screen that nobody sees: a GTK window, Chromium and a terminal. On Ubuntu, `chromium` is a snap and does not start there. Use the browser of Playwright, or Chromium from another source.
