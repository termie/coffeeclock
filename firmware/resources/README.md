# Resource provenance

`terminus-ascii.bin` contains the 12 bitmap rows (MSB first) of each glyph
U+0020..U+007E in CircuitPython 11.0.0's
[`tools/fonts/ter-u12n.bdf`](https://github.com/adafruit/circuitpython/blob/11.0.0/tools/fonts/ter-u12n.bdf).
It is the same 6×12 Terminus face used by `terminalio.FONT` on MagTag.
Copyright (C) 2018 Dimitar Toshkov Zhekov; SIL OFL 1.1, see `Terminus-LICENSE`.
The generated subset is for embedded rendering, not a separately distributed font.

`standard.bin` and `standard-fpc7519.bin` are the exact contents of
`ssd1680_display_start_sequence` and `ssd1680_fpc7519_display_start_sequence`
from CircuitPython 11.0.0
[`ports/espressif/boards/adafruit_magtag_2.9_grayscale/board.c`](https://github.com/adafruit/circuitpython/blob/11.0.0/ports/espressif/boards/adafruit_magtag_2.9_grayscale/board.c).
Copyright (c) 2020 Scott Shawcroft for Adafruit Industries; MIT,
see `CircuitPython-LICENSE`. Inline comments were removed and DELAY expanded
as 0x80. No waveform values were altered.
