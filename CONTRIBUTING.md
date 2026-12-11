# Contributing to Vision

Thanks for helping! This page explains how the code is organized and the few rules we follow.

## Where things are

| Path | What it does |
| --- | --- |
| `ui/*.slint` | What everything looks like: layout, colors from the theme, animations |
| `src/main.rs` | Starts the app and connects the pieces |
| `src/island.rs` | The island at the top of the screen |
| `src/dock.rs` | The dock at the bottom of the screen |
| `src/menu.rs` | The menu that opens when the tray icon is clicked (`ui/menu.slint`) |
| `src/dock_menu.rs` | The right-click menu of dock icons (`ui/dock_menu.slint`) |
| `src/auto_hide.rs` | Decides when the dock slides away and comes back |
| `src/splash.rs` | The opening card with the logo (`ui/splash.slint`) |
| `src/window_previews.rs` | Live pictures of an app's windows above the dock (`ui/preview.slint`, `platform/windows/thumbnails.rs`) |
| `src/language.rs`, `lang/` | Languages: the `.po` translation files and how to add one |
| `src/flyout.rs` | The weather and sound panels above the dock (`ui/flyout.slint`) |
| `src/app_list.rs` | The list of installed apps above the dock, to open or pin them (`ui/app_list.slint`, `platform/*/apps.rs`) |
| `src/app_reader.rs` | The helper process (`vision read-apps`) that reads the apps and their icons, so their memory goes away with it |
| `assets/vision-icons.ttf` | The font of the small symbols, built by `tools/make_icon_font.py` from Microsoft's open Fluent UI System Icons (MIT, `assets/vision-icons-LICENSE.txt`) |
| `src/installer.rs` | `Vision-Setup.exe`: the installer window (`ui/setup.slint`) and `vision.exe uninstall` |
| `src/claude_setup.rs` | Adds or removes Vision in Claude Code's `settings.json` (hooks and status line) |
| `src/claude_account.rs` | The Claude tab's sign in / open Claude Code button |
| `src/popup.rs` | What both menus share: open above everything, close when clicking elsewhere |
| `src/updater.rs` | Checks GitHub releases and installs new versions |
| `src/screenshots.rs` | `vision.exe screenshots <folder>`: draws the README pictures with sample data |
| `src/tools.rs` | The island's timer and clipboard history, and their buttons |
| `src/countdown.rs` | Timer rules: start, pause, finish (no system code, fully tested) |
| `src/clipboard_history.rs` | Clipboard history rules: newest first, no repeats, limited length |
| `src/file_shelf.rs` | The files dropped on the island, for its Files tab |
| `src/overlay.rs` | What both windows share: staying in place and letting clicks pass through |
| `src/live_data.rs` | The information every window shows (`ui/live_data.slint`) and their buttons |
| `src/system_monitor.rs` | Processor, memory, network, battery, volume and microphone numbers |
| `src/weather.rs` | Forecast from Open-Meteo, on a background thread |
| `src/media.rs` | Watches what is playing on a background thread, runs the media buttons |
| `src/claude.rs` | Claude Code status and usage: written by `vision claude-hook` and `vision claude-statusline`, read by the island |
| `src/settings.rs` | Reads `config.toml` |
| `src/theme.rs` | Reads theme files |
| `src/platform/` | The **only** code that talks to the system directly (all `unsafe` lives here): `windows/` and `linux/` have the same modules and functions, and `platform/mod.rs` picks one |
| `themes/*.toml` | Built-in themes |

New to [Slint](https://slint.dev)? Its docs are short and good. The `.slint` files are compiled
into Rust types by `build.rs`; you use them through `src/ui.rs`.

## Adding a dock widget

1. Draw it in `ui/dock_widgets.slint`, reading its data from `LiveData`.
2. Add its kind to `DockItemKind` (`ui/dock.slint`) and show it in the `for item in items` list.
3. Add it to `DockItemSettings` (`src/settings.rs`) and map it in `widget_kind` and
   `resting_width` (`src/dock.rs`).
4. If it needs new data, add a field to `LiveData` and fill it from `src/live_data.rs`.
5. Document its `type` in `config.example.toml`.

## Rules

1. **Readable first.** Full names (`cursor_position`, not `cp`), short functions, and a comment
   whenever the *why* is not obvious. Every file starts with a comment saying what it is for.
2. **`unsafe` only in `src/platform/`**, wrapped in a safe function, with a `// SAFETY:` comment
   explaining why the call is correct.
3. **Anything visual belongs in the theme.** If you add a color or size, add it to
   `ui/theme.slint`, `src/theme.rs` and every file in `themes/`.
4. **Errors are shown, not hidden.** Show user-facing problems in the island with a clear message.

## Before opening a pull request

```sh
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

The same checks run automatically on every pull request.
