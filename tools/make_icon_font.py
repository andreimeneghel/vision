"""Makes assets/vision-icons.ttf, the font of Vision's small symbols (play, volume, Wi-Fi...).

Vision's .slint files write each symbol as a character from Windows' "Segoe Fluent Icons"
font, like "\\u{E768}" for play. That font only exists on Windows and may not be shared, so
this script builds a small font with the same characters, drawn from Microsoft's open
"Fluent UI System Icons" (MIT license, the same designs): https://github.com/microsoft/fluentui-system-icons

To add a symbol: add a line to SYMBOLS, then run (needs `pip install fonttools`):

    curl -LO https://raw.githubusercontent.com/microsoft/fluentui-system-icons/main/fonts/FluentSystemIcons-Regular.ttf
    curl -LO https://raw.githubusercontent.com/microsoft/fluentui-system-icons/main/fonts/FluentSystemIcons-Regular.json
    python tools/make_icon_font.py FluentSystemIcons-Regular.ttf FluentSystemIcons-Regular.json
"""

import json
import sys

from fontTools import subset
from fontTools.ttLib import TTFont

# Character used in Vision (the Segoe Fluent Icons code) -> Fluent UI System Icons name.
SYMBOLS = {
    0xE701: "wifi_1",
    0xE70E: "chevron_up",
    0xE70F: "edit",
    0xE710: "add",
    0xE711: "dismiss",
    0xE713: "settings",
    0xE718: "pin",
    0xE71A: "record_stop",
    0xE720: "mic",
    0xE72C: "arrow_clockwise",
    0xE72E: "lock_closed",
    0xE738: "subtract",
    0xE73E: "checkmark",
    0xE740: "full_screen_maximize",
    0xE74A: "arrow_up",
    0xE74B: "arrow_down",
    0xE74F: "speaker_mute",
    0xE767: "speaker_2",
    0xE768: "play",
    0xE769: "pause",
    0xE77A: "pin_off",
    0xE77F: "clipboard_paste",
    0xE783: "error_circle",
    0xE7E8: "power",
    0xE7F4: "tv",
    0xE80F: "home",
    0xE838: "folder_open",
    0xE839: "desktop",  # A wired connection, like Windows draws it.
    0xE892: "previous",
    0xE893: "next",
    0xE895: "arrow_sync",
    0xE896: "arrow_download",
    0xE8A5: "document",
    0xE8A9: "grid",
    0xE8B7: "folder",
    0xE8C8: "copy",
    0xE916: "timer",
    0xE99A: "bot",
    0xEC4F: "music_note_2",
    0xF781: "mic_off",
    # The app list (src/app_list.rs): search and apps.
    0xE721: "search",
    0xE71D: "apps",
    # The island's "Clear temporary data" button.
    0xE74D: "delete",
    # Pictures in the clipboard history.
    0xEB9F: "image",
    # The dock's notification bell.
    0xEA8F: "alert",
    # The Vision menu's folded lists.
    0xE70D: "chevron_down",
    # Widgets: Task Manager, Show desktop, sunrise and sunset, moon phase.
    0xE9D9: "pulse",
    0xE7C4: "desktop_arrow_down",
    0xE706: "weather_sunny",
    0xE708: "weather_moon",
}

FAMILY_NAME = "Vision Icons"
OUTPUT = "assets/vision-icons.ttf"


def main(font_path: str, names_path: str) -> None:
    with open(names_path, encoding="utf-8") as names_file:
        codes_by_name = json.load(names_file)

    # Keep only the symbols Vision uses.
    source_codes = {}
    for vision_code, name in SYMBOLS.items():
        full_name = f"ic_fluent_{name}_24_regular"
        if full_name not in codes_by_name:
            sys.exit(f"{full_name} is not in {names_path}")
        source_codes[vision_code] = codes_by_name[full_name]

    font = TTFont(font_path)
    options = subset.Options()
    options.name_IDs = ["*"]
    options.notdef_outline = True
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=list(source_codes.values()))
    subsetter.subset(font)

    # Give each drawing Vision's character instead of the original one.
    glyph_by_source_code = font.getBestCmap()
    for table in font["cmap"].tables:
        if table.isUnicode():
            table.cmap = {vision_code: glyph_by_source_code[source] for vision_code, source in source_codes.items()}

    for record in font["name"].names:
        if record.nameID in (1, 16):
            record.string = FAMILY_NAME
        elif record.nameID in (4,):
            record.string = f"{FAMILY_NAME} Regular"
        elif record.nameID == 6:
            record.string = "VisionIcons-Regular"
    center_every_glyph(font)
    font.save(OUTPUT)
    print(f"Wrote {OUTPUT} with {len(source_codes)} symbols.")


def center_every_glyph(font: TTFont) -> None:
    """Moves each drawing to the middle of its width.

    The source font relies on left side bearings that do not match its outlines, and saving the
    subset moves every drawing against the left edge, so icons looked shifted to the left.
    """
    glyphs = font["glyf"]
    metrics = font["hmtx"].metrics
    for name in font.getGlyphOrder():
        glyph = glyphs[name]
        if glyph.numberOfContours <= 0:
            continue
        glyph.recalcBounds(glyphs)
        advance, _ = metrics[name]
        shift = round((advance - (glyph.xMax - glyph.xMin)) / 2 - glyph.xMin)
        glyph.coordinates.translate((shift, 0))
        glyph.recalcBounds(glyphs)
        metrics[name] = (advance, glyph.xMin)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2])
