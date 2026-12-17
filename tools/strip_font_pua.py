#!/usr/bin/env python3
"""Remove the Private Use Area (U+E000-U+F8FF) from the bundled Inter fonts.

Inter defines ~300 glyphs in the same codepoints Phosphor uses for its icons, so
without this some icons render as Inter's glyphs. Every other glyph and OpenType
feature is kept. Usage: python3 tools/strip_font_pua.py assets   (needs fonttools)
"""
import sys
from fontTools.ttLib import TTFont
from fontTools import subset

folder = sys.argv[1] if len(sys.argv) > 1 else "assets"
for w in ["Regular", "Medium", "SemiBold", "Bold", "Black"]:
    path = f"{folder}/Inter-{w}.ttf"
    font = TTFont(path)
    keep = [c for c in font.getBestCmap() if not (0xE000 <= c <= 0xF8FF)]
    opts = subset.Options()
    opts.layout_features = ["*"]; opts.name_IDs = ["*"]; opts.name_languages = ["*"]
    opts.notdef_outline = True; opts.glyph_names = True; opts.hinting = True; opts.legacy_kern = True
    s = subset.Subsetter(opts); s.populate(unicodes=keep); s.subset(font)
    font.save(path)
    print(f"{w}: kept {len(keep)} codepoints")
