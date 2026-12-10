<div align="center">

<img src="docs/logo.png" alt="Vision logo" width="112">

# Vision

**English** · [Português](README.pt-BR.md)

**A Dynamic Island and a macOS-style dock for Windows, written in Rust.**

Music, weather, a timer, your clipboard, files at hand and what Claude Code is doing,
one glance away. Native, light, themeable and open source.

[![CI](https://github.com/andreimeneghel/vision/actions/workflows/ci.yml/badge.svg)](https://github.com/andreimeneghel/vision/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/andreimeneghel/vision?label=download)](https://github.com/andreimeneghel/vision/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4)

<img src="docs/screenshots/island-home.png" alt="The island opened on its Home tab: weather, clock, timer, system usage, now playing and Claude usage" width="720">

<img src="docs/screenshots/dock-dark.png" alt="The dock: Start button, apps, music, calendar, weather, system, Claude usage, downloads, recycle bin and tray" width="100%">

</div>

## What it does

### The island

A black pill at the top of the screen, like a notch. It shows what Claude Code is doing, a
running timer, or the music playing. Hover it and it opens into a panel with tabs. Pin it to
keep it open.

<img src="docs/screenshots/island-compact.png" alt="The small island showing Claude Code working" width="380">

| | |
| --- | --- |
| <img src="docs/screenshots/island-home.png" alt="Home tab"> | <img src="docs/screenshots/island-music.png" alt="Music tab"> |
| **Home.** Weather, clock and volume, the timer, processor, memory and network, what is playing and your Claude usage, all at once. | **Music.** Album art, play / pause / next / previous and volume, for any app that plays media (Spotify, browsers, Media Player...). |
| <img src="docs/screenshots/island-claude.png" alt="Claude tab"> | <img src="docs/screenshots/island-timer.png" alt="Timer tab"> |
| **Claude.** How much of your 5-hour and weekly limits is used, and every Claude Code session with how full its conversation is. | **Timer.** 1 to 60 minutes (25 is one pomodoro). The small island counts down and a sound plays at the end. |
| <img src="docs/screenshots/island-files.png" alt="Files tab"> | <img src="docs/screenshots/island-clipboard.png" alt="Clipboard tab"> |
| **Files.** Drop files on the island to keep them at hand: open them, copy them to paste anywhere, or show them in their folder. | **Clipboard.** The last texts you copied; click one to copy it again. Kept in memory only, and what password managers mark as private is never recorded. |

Every tab also has quick buttons: **microphone** on/off, **pin** the panel open, **lock** the computer, and the **Vision menu**.

### The dock

- **Real Windows icons**, a dot under open apps, icons that grow under the mouse.
- **Hides itself** like on macOS: it slides away when the mouse leaves and comes back when
  the mouse touches the bottom of the screen (can be turned off).
- **Drag to arrange**, like the taskbar: drag icons to reorder them, drag an open app to pin
  it, drag files or programs from File Explorer to pin them. Right-click an icon to pin,
  unpin or close it.
- **Widgets:** music, calendar, clock, weather, processor and memory, network speed,
  Claude usage, and a tray area with battery, network, volume and the hidden tray icons.
  Network, volume and the hidden icons open **right above the dock**.

<img src="docs/screenshots/dock-light.png" alt="The dock with the light theme" width="100%">

### The Vision menu

<img src="docs/screenshots/menu.png" alt="The Vision menu" width="300" align="right">

Click the Vision icon in the tray:

- hide the Windows taskbar (it stays hidden even when the mouse touches the bottom);
- auto-hide the dock, or keep it always shown;
- turn the island on or off, or keep it open;
- start with Windows;
- microphone and volume;
- switch themes;
- edit settings, reload, quit;
- install updates.

Right-click the tray icon for a plain Windows menu.

### And also

- **Hides in full screen:** the island and the dock step aside for games, videos and
  presentations.
- **Updates itself** from the releases of this repository (can be turned off).
- **Themes:** every color and size is in a small TOML file you can copy and change.
- **Light:** native Rust with [Slint](https://slint.dev). No browser engine inside; about
  50 MB of memory and around 1% of one processor core.

<br clear="right">

## Install

<img src="docs/screenshots/installer.png" alt="The Vision installer" width="320" align="right">

1. Download **`Vision-Setup.exe`** from the [latest release](https://github.com/andreimeneghel/vision/releases/latest).
2. Open it and choose how you want Vision: the taskbar hidden, the dock hiding itself, the
   island, starting with Windows, Claude Code status, dark or light. Everything is already set
   the way most people like it, so you can just press **Install**.
3. Vision opens. Click its icon in the tray for the menu.

It installs for your user only, without administrator rights, adds Vision to the Start menu
and to **Settings > Apps** (uninstall from there; your settings are kept). Running the
installer again updates Vision and starts from your current choices.

Windows SmartScreen may warn about an unknown publisher the first time, because the program
is not signed. Choose **More info > Run anyway**, or build it yourself (below).

<br clear="right">

### Build from source

You need [Rust](https://rustup.rs) (stable) on Windows 10 or 11.

```sh
git clone https://github.com/andreimeneghel/vision.git
cd vision
cargo run --release
```

## Settings

On the first run Vision creates `%APPDATA%\vision\config.toml`. Every option is explained
in [`config.example.toml`](config.example.toml): the dock items and their order, the weather
city, hiding the taskbar, automatic updates. Open it from **Vision menu > Edit settings**;
changes from the menu and from dragging in the dock are saved there too. If something is
wrong, the island tells you what.

## Claude Code integration

### Status: working, needs you, done

Claude Code reports what it is doing through
[hooks](https://code.claude.com/docs/en/hooks) that run `vision.exe claude-hook`. Add this to
`%USERPROFILE%\.claude\settings.json`, with the path to your `vision.exe` (forward slashes):

```json
{
  "hooks": {
    "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "C:/path/to/vision.exe claude-hook" }] }],
    "PreToolUse":       [{ "hooks": [{ "type": "command", "command": "C:/path/to/vision.exe claude-hook" }] }],
    "Notification":     [{ "hooks": [{ "type": "command", "command": "C:/path/to/vision.exe claude-hook" }] }],
    "Stop":             [{ "hooks": [{ "type": "command", "command": "C:/path/to/vision.exe claude-hook" }] }],
    "SessionEnd":       [{ "hooks": [{ "type": "command", "command": "C:/path/to/vision.exe claude-hook" }] }]
  }
}
```

### Usage percentages

Claude Code shares how full each conversation is and, for Pro / Max subscribers, the 5-hour
and weekly limits, only with its [status line](https://code.claude.com/docs/en/statusline).
Make Vision your status line: it saves the numbers for the island and the dock, and prints a
short line like `Opus 5.5 · context 8% · 5h 23% · week 41%` at the bottom of Claude Code.

```json
{
  "statusLine": { "type": "command", "command": "C:/path/to/vision.exe claude-statusline" }
}
```

Nothing leaves your computer: everything is written to small files in `%APPDATA%\vision`,
which the island reads every second.

## Themes

Built-in themes are in [`themes/`](themes). To make your own:

1. Copy `themes/dark.toml` to `%APPDATA%\vision\themes\my-theme.toml`.
2. Change the colors and sizes (every key is explained in the file).
3. Pick it in the Vision menu.

Made a nice theme? Open a pull request adding it to `themes/`.

## Privacy

- **Weather:** only the city name you set is sent to [Open-Meteo](https://open-meteo.com) (free, no account).
- **Updates:** Vision asks GitHub for the latest version number every few hours. Turn it off
  with `auto_update = false`.
- Nothing else goes over the network. The clipboard history and the files list live in memory only.

## How it is built

| Path | What it does |
| --- | --- |
| [`ui/`](ui) | What everything looks like, in [Slint](https://slint.dev): layout, animations, colors from the theme |
| [`src/island.rs`](src/island.rs), [`src/dock.rs`](src/dock.rs), [`src/menu.rs`](src/menu.rs) | The three windows and what their buttons do |
| [`src/windows_api/`](src/windows_api) | The only code that talks to Windows directly; all `unsafe` code lives here |
| [`src/updater.rs`](src/updater.rs) | Installs new releases from GitHub |

The full map is in [CONTRIBUTING.md](CONTRIBUTING.md). The pictures above are drawn by
`vision.exe screenshots docs/screenshots`, with sample data, so they can be updated after
any change to the look.

## Roadmap

- [x] Island with tabs: home, music, timer, Claude, files, clipboard
- [x] Dock with real icons, widgets, drag to arrange and pin
- [x] Claude Code status and usage
- [x] Vision menu, themes, autostart, full screen detection, automatic updates
- [ ] More widgets: notes, screenshots, color picker, countdown to a date
- [ ] Multiple monitors
- [ ] Blurred dock background

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). The code is written to be read: if any part is hard
to understand, that is a bug, so please open an issue.

To publish a release, set `version` in `Cargo.toml`, then push a tag with the same number
(`git tag v0.2.0 && git push origin v0.2.0`). GitHub builds `vision.exe` and attaches it to
the release; running copies of Vision install it within a few hours.

## License

[MIT](LICENSE). Vision is not affiliated with Apple or Anthropic.
