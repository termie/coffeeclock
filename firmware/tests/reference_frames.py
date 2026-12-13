"""Regenerate pixel fixtures using the REAL Python UI and Adafruit Label 3.3.4.

Usage (via devenv): python firmware/tests/reference_frames.py /path/to/Display_Text
The path must contain adafruit_display_text/{__init__,label}.py from tag 3.3.4.
Only displayio/fontio hardware primitives are stubbed; Label computes all bounds,
spacing, tabs and anchoring. No board or network is accessed by this script.
"""
import importlib.util
from pathlib import Path
import sys
import types
import time
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests"))
from test_coffeeclock import _FakeHarness


class Group(list):
    def __init__(self, *, x=0, y=0, scale=1):
        super().__init__()
        self.x, self.y, self.hidden = x, y, False
        self.__dict__["scale"] = scale


class Bitmap:
    def __init__(self, width, height, count):
        self.width, self.height = width, height
        self.data = {}

    def __setitem__(self, key, value):
        self.data[key] = value


class Palette(list):
    def __init__(self, count):
        super().__init__([0] * count)

    def make_transparent(self, index):
        pass

    def make_opaque(self, index):
        pass


class TileGrid:
    def __init__(self, bitmap, *, x=0, y=0, default_tile=0, **kwargs):
        self.bitmap, self.x, self.y, self.tile = bitmap, x, y, default_tile


FONT = (ROOT / "firmware/resources/terminus-ascii.bin").read_bytes()


class BuiltinFont:
    def get_bounding_box(self):
        return (6, 12)

    def get_glyph(self, code):
        if not 32 <= code <= 126:
            return None
        return types.SimpleNamespace(bitmap=FONT, tile_index=code - 32, width=6,
                                     height=12, dx=0, dy=0, shift_x=6, shift_y=0)


def raster(node, frame, x=0, y=0, scale=1):
    if getattr(node, "hidden", False):
        return
    x += node.x * scale
    y += node.y * scale
    if isinstance(node, Group):
        for child in node:
            raster(child, frame, x, y, scale * node.__dict__.get("scale", 1))
    else:
        if node.bitmap is FONT:
            pixels = [(gx, gy) for gy in range(12) for gx in range(6)
                      if FONT[node.tile * 12 + gy] & (0x80 >> gx)]
        else:
            # UI background is white; only arrow bitmaps contain black pixels.
            pixels = [key for key, value in node.bitmap.data.items() if value]
        for gx, gy in pixels:
            for sx in range(scale):
                for sy in range(scale):
                    px, py = x + gx * scale + sx, y + gy * scale + sy
                    if 0 <= px < 296 and 0 <= py < 128:
                        bit = (295 - px) * 128 + py
                        frame[bit // 8] &= ~(0x80 >> (bit % 8))


def main():
    source = Path(sys.argv[1]) / "adafruit_display_text"
    h = _FakeHarness()
    displayio = h._modules["displayio"]
    displayio.Group, displayio.Bitmap = Group, Bitmap
    displayio.Palette, displayio.TileGrid = Palette, TileGrid
    h._modules["terminalio"].FONT = BuiltinFont()
    with patch.dict(sys.modules, h._modules):
        for name, file in [("adafruit_display_text", "__init__.py"),
                           ("adafruit_display_text.label", "label.py")]:
            spec = importlib.util.spec_from_file_location(name, source / file)
            module = importlib.util.module_from_spec(spec)
            sys.modules[name] = module
            spec.loader.exec_module(module)
            h._modules[name] = module
        h._modules["adafruit_display_text"].label = h._modules["adafruit_display_text.label"]
        mod = h.load_module()
        cfg = {"idle_title": "PLEASE", "idle_subtitle": "first\nsecond",
               "brewed_title": "BREWED AT"}
        for name, screen, battery in [("idle", (False, 0, 255), 0),
                                       ("brewed", (True, 1700000000, 0), 138)]:
            config = dict(cfg, offset_seconds=0, stages=((0, "first\nsecond"),))
            ui = mod.build_ui(config, battery)
            with patch.object(mod.time, "localtime", time.gmtime):
                mod.apply_screen(ui, screen, config)
            frame = bytearray([255] * (296 * 128 // 8))
            raster(ui["group"], frame)
            (Path(__file__).parent / "fixtures" / f"{name}.bin").write_bytes(frame)
        group = Group()
        for text, y in [("first\nsecond", 25), ("first\n", 64), ("\nfirst\tsecond", 100)]:
            mod.add_label(group, text, 1, 148, y)
        frame = bytearray([255] * (296 * 128 // 8))
        raster(group, frame)
        (Path(__file__).parent / "fixtures/labels.bin").write_bytes(frame)


if __name__ == "__main__":
    main()
