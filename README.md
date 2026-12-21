<div align="center">

<img src="docs/logo.png" alt="Vision logo" width="104">

# Vision

**A macOS-style dock for Windows and Linux, with a Dynamic Island on top.**

The dock replaces the taskbar: your apps with their real icons, widgets for music, weather,
calendar and system load, and it hides until you need it. The island at the top shows the
song playing, a timer or what Claude Code is doing.

**English** · [Português](README.pt-BR.md)

[![Download](https://img.shields.io/github/v/release/andreimeneghel/vision?label=download&color=0A84FF)](https://github.com/andreimeneghel/vision/releases/latest)
[![CI](https://github.com/andreimeneghel/vision/actions/workflows/ci.yml/badge.svg)](https://github.com/andreimeneghel/vision/actions/workflows/ci.yml)
![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4)
![Ubuntu](https://img.shields.io/badge/Ubuntu-24.04%2B-E95420)
[![License: MIT](https://img.shields.io/badge/license-MIT-lightgrey.svg)](LICENSE)
[![Buy me a coffee](https://img.shields.io/badge/Buy%20me%20a%20coffee-FFDD00?logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/andreimeneghel)

<br>

<img src="docs/screenshots/dock-dark.png" alt="The dock with apps and widgets" width="100%">

<img src="docs/screenshots/island-home.png" alt="The island opened on its Home tab" width="560">

</div>

## Features

### The dock

It takes the place of the Windows taskbar (or sits over the Ubuntu dock):

- the system's real icons, open apps with a dot, icons that grow under the mouse;
- the red badges apps put on their taskbar button (Slack's or Discord's unread messages), and
  a bell with the notification center's count that opens it (Windows);
- pin apps from a searchable list of everything installed (right-click > **Apps…**), or drag
  apps and files in; drag icons and widgets to arrange them; right-click to remove or add widgets;
- widgets for music, calendar, weather (with a live sky), processor and memory, network,
  Claude usage and the tray;
- click the weather for the next hours and days, or the music or speaker for a sound panel;
- three sizes, and on two monitors it follows the mouse to the screen you are using;
- hides itself until the mouse touches the bottom of the screen, like on a Mac.

### The island

A black pill at the top of the screen:

- shows what Claude Code is doing, a running timer, or the song playing;
- pops out the new song with its buttons when the music changes;
- opens into a panel when you hover it, with tabs for music, a timer, Claude Code usage,
  files you dropped on it (only a link to them: the files stay where they are), and your
  recent copies, texts and pictures, still there after a restart (the trash button clears them);
- can be pinned open, hide itself, or be turned off.

**And also:** hides in full screen games and videos, a tray menu for every option, eleven
themes (dark, light, glass, ocean, sunset, mint, rose, and four with a little animation: a
cat walking on the dock, snow, cherry petals and twinkling stars), English, Portuguese, Spanish, French, German and Russian (more translations are welcome, see
[`src/language.rs`](src/language.rs)), automatic updates, and an installer that sets everything up for you.

<details>
<summary><b>More screenshots</b></summary>
<br>

| | |
| :-: | :-: |
| <img src="docs/screenshots/island-new-song.png" alt="A new song"> | <img src="docs/screenshots/island-claude.png" alt="Claude tab"> |
| The song changed | Claude Code usage and sessions |
| <img src="docs/screenshots/island-timer.png" alt="Timer tab"> | <img src="docs/screenshots/island-files.png" alt="Files tab"> |
| Timer | Files at hand |
| <img src="docs/screenshots/menu.png" alt="Vision menu" width="300"> | <img src="docs/screenshots/installer.png" alt="Installer" width="300"> |
| The Vision menu | The installer |
| <img src="docs/screenshots/weather-panel.png" alt="Weather panel" width="300"> | <img src="docs/screenshots/sound-panel.png" alt="Sound panel" width="300"> |
| Click the weather | Click the music or the speaker |
| <img src="docs/screenshots/app-list.png" alt="The list of installed apps" width="300"> | |
| Pin apps from a list (right-click the dock > Apps…) | |

<img src="docs/screenshots/dock-light.png" alt="The dock with the light theme" width="100%">
<img src="docs/screenshots/dock-glass.png" alt="The dock with the glass theme" width="100%">
<img src="docs/screenshots/dock-ocean.png" alt="The dock with the ocean theme" width="100%">
<img src="docs/screenshots/dock-sunset.png" alt="The dock with the sunset theme" width="100%">
<img src="docs/screenshots/dock-mint.png" alt="The dock with the mint theme" width="100%">
<img src="docs/screenshots/dock-rose.png" alt="The dock with the rose theme" width="100%">
<img src="docs/screenshots/dock-kitty.png" alt="The dock with the kitty theme: a cat walks along its top" width="100%">
<img src="docs/screenshots/dock-snow.png" alt="The dock with the snow theme" width="100%">
<img src="docs/screenshots/dock-sakura.png" alt="The dock with the sakura theme" width="100%">
<img src="docs/screenshots/dock-starry.png" alt="The dock with the starry night theme" width="100%">

</details>

## Install

### Windows

1. Download **[Vision-Setup.exe](https://github.com/andreimeneghel/vision/releases/latest)**.
2. Open it, check the options (they already come set the way most people like) and press
   **Install**.
3. Vision starts. Click its icon in the tray for the menu.

It installs for your user only, without administrator rights, and appears in the Start menu
and in **Settings > Apps**, where you can uninstall it (your settings are kept). Vision
updates itself when a new version comes out.

> Windows may warn about an unknown publisher the first time, because Vision is not signed.
> Choose **More info > Run anyway**, or [build it yourself](#build-it-yourself).

### Linux (Ubuntu)

1. Download **[Vision-linux-amd64.deb](https://github.com/andreimeneghel/vision/releases/latest/download/Vision-linux-amd64.deb)**.
2. Open it to install it, or run `sudo apt install ./Vision-linux-amd64.deb`.
3. Open **Vision** from the app list. In its menu you can make it start with the desktop and
   turn Ubuntu's own dock off while Vision is open.

Vision runs as an X11 app, which works in both kinds of Ubuntu session. In a Wayland session
(the default) the dock lists only the open apps that also run as X11 apps; apps made for Wayland,
like Files and Firefox, are still pinned and opened from the dock, but do not show their dot.
On Ubuntu 24.04 you can pick **Ubuntu on Xorg** on the login screen (the gear) to see every app.

The dock's Apps button opens the list of every installed app. When a new version comes out,
the menu offers it: **Install update** asks for your password and installs it. What is not on
Linux yet: live window previews (the list of windows still opens), notification badges, and
the Windows tray flyouts (the tray buttons open Settings).

## Claude Code

Vision shows each Claude Code session (working, needs you, done), how full its conversation
is, and your 5-hour and weekly limits. The Windows installer connects it for you; on Linux,
Vision connects it when it starts (run `vision disconnect-claude` to undo it for good). The Claude tab of
the island has a button to sign in or open Claude Code.

<details>
<summary>Connect it by hand</summary>
<br>

Add this to `~/.claude/settings.json` (`%USERPROFILE%\.claude\settings.json` on Windows), with
the path to your `vision.exe` (on Linux, `/usr/bin/vision`):

```json
{
  "hooks": {
    "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "\"C:/path/to/vision.exe\" claude-hook" }] }],
    "PreToolUse":       [{ "hooks": [{ "type": "command", "command": "\"C:/path/to/vision.exe\" claude-hook" }] }],
    "Notification":     [{ "hooks": [{ "type": "command", "command": "\"C:/path/to/vision.exe\" claude-hook" }] }],
    "Stop":             [{ "hooks": [{ "type": "command", "command": "\"C:/path/to/vision.exe\" claude-hook" }] }],
    "SessionEnd":       [{ "hooks": [{ "type": "command", "command": "\"C:/path/to/vision.exe\" claude-hook" }] }]
  },
  "statusLine": { "type": "command", "command": "\"C:/path/to/vision.exe\" claude-statusline" }
}
```

The [hooks](https://code.claude.com/docs/en/hooks) report what each session is doing. The
[status line](https://code.claude.com/docs/en/statusline) is the only place Claude Code shares
usage numbers; Vision saves them and prints a short line like
`Opus 5.5 · context 8% · 5h 23% · week 41%`.

</details>

## Settings and themes

Everything can be changed from the Vision menu. The full list of options, with an explanation
of each, is in [`config.example.toml`](config.example.toml) (on Linux,
[`config.example.linux.toml`](config.example.linux.toml)); your copy lives in
`%APPDATA%\vision\config.toml` on Windows and `~/.config/vision/config.toml` on Linux
(**Vision menu > Edit settings**).

To make a theme, copy [`themes/dark.toml`](themes/dark.toml) to the `themes` folder next to it,
change the colors and pick it in the menu. [`themes/glass.toml`](themes/glass.toml) and
[`themes/ocean.toml`](themes/ocean.toml) show the optional effects: a background that fades
between two colors, a sheen, a colored shadow, and a line around the island; [`themes/kitty.toml`](themes/kitty.toml)
shows the animations (`decoration`). Pull requests with new themes are welcome.

## Privacy

Nothing about you leaves your computer. The weather sends only the city you set to
[Open-Meteo](https://open-meteo.com) (with `city = "auto"`, the default, your city comes first from Windows' location service, rounded to
about 1 km and named by [BigDataCloud](https://www.bigdatacloud.com), or else from your internet address
through [ipwho.is](https://ipwho.is)), and the updater asks GitHub for the latest version number
(turn it off with `auto_update = false`). The clipboard history and the files list live in
memory only, and Claude Code data stays in small files in Vision's settings folder.

## Build it yourself

You need [Rust](https://rustup.rs) on Windows 10 or 11, or on Linux with the X11 and font
libraries (on Ubuntu: `sudo apt install build-essential pkg-config libfontconfig1-dev libxkbcommon-dev`):

```sh
git clone https://github.com/andreimeneghel/vision.git
cd vision
cargo run --release
```

The code is written to be read: [CONTRIBUTING.md](CONTRIBUTING.md) explains where everything
is, and if any part is hard to understand, that is a bug, so please open an issue. To publish
a release, change `version` in `Cargo.toml` and push to `main`: GitHub builds
`Vision-Setup.exe` and the Linux `.deb` and publishes them, and running copies update themselves.

The pictures here are drawn by `vision.exe screenshots docs/screenshots` with sample data.

## License

[MIT](LICENSE). Vision is not affiliated with Apple or Anthropic.

## Support

If Vision is useful to you, you can support its development:

<a href="https://buymeacoffee.com/andreimeneghel"><img src="https://cdn.buymeacoffee.com/buttons/v2/default-yellow.png" alt="Buy me a coffee" height="48"></a>
