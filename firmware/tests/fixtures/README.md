# Python reference frames

Generated with `../reference_frames.py`, `device/code.py`, Adafruit Display_Text
3.3.4 (`adafruit_display_text/__init__.py` and `label.py`), and
`firmware/resources/terminus-ascii.bin`. Library source:
https://github.com/adafruit/Adafruit_CircuitPython_Display_Text/tree/3.3.4

Each file is 4736 bytes, MSB-first physical SSD1680 RAM: white=1,
logical (x,y) maps to (y,295-x). No credentials or hardware captures.

- `idle.bin`: PLEASE, multiline subtitle, outer button hints.
- `brewed.bin`: BREWED AT 22:13, multiline freshness, battery < 10%.
- `labels.bin`: multiline, trailing newline, leading newline and tab expansion.

The generator executes the actual upstream Label, not a reimplementation of its
layout. Hardware-only stubs supply builtin glyph metrics and composite pixels.
The normal firmware Rust tests use these checked-in fixtures without network or
an upstream library installation. See `firmware/README.md` for regeneration.
