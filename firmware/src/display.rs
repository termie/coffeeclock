use coffeeclock_core::{Button, Config, RefreshMode, RenderRequest, Screen, StartupStatus};

pub const WIDTH: usize = 296;
pub const HEIGHT: usize = 128;
pub const FRAME_BYTES: usize = WIDTH * HEIGHT / 8;
// shortcut: only visible ASCII terminalio glyphs are bundled; add locale glyphs for Unicode labels.
const FONT: &[u8; 95 * 12] = include_bytes!("../resources/terminus-ascii.bin");
pub const STANDARD: &[u8] = include_bytes!("../resources/standard.bin");
pub const STANDARD_FPC7519: &[u8] = include_bytes!("../resources/standard-fpc7519.bin");
pub const MONO_FULL: &[u8] = &[
    0x12, 0x80, 0, 20, 0x11, 0, 1, 3, 0x3c, 0, 1, 5, 0x18, 0, 1, 0x80, 0x01, 0, 3, 0x27, 1, 0,
    0x4e, 0, 1, 0, 0x4f, 0, 2, 0, 0, 0x22, 0, 1, 0xf7,
];
pub const MONO_FAST: &[u8] = &[
    0x12, 0x80, 0, 20, 0x11, 0, 1, 3, 0x3c, 0, 1, 0x80, 0x01, 0, 3, 0x27, 1, 0, 0x4e, 0, 1, 0,
    0x4f, 0, 2, 0, 0, 0x1a, 0, 1, 0x64, 0x22, 0, 1, 0xd7,
];

/// Physical RAM is 128 columns x 296 rows, MSB first, white=1 in BOTH planes.
/// CircuitPython rotation 270 maps logical (x,y) to physical (y,295-x).
pub struct Frame(pub [u8; FRAME_BYTES]);
impl Default for Frame {
    fn default() -> Self {
        Self([0xff; FRAME_BYTES])
    }
}
impl Frame {
    pub fn black(&mut self, x: i32, y: i32) {
        if (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y) {
            let bit = (WIDTH - 1 - x as usize) * HEIGHT + y as usize;
            self.0[bit / 8] &= !(0x80 >> (bit % 8));
        }
    }
    // terminalio.FONT's 6x12 fixed cells. Unsupported glyphs are skipped, as Label does.
    pub fn label(&mut self, text: &str, scale: i32, x: i32, y: i32, centered: bool) {
        let text = text.replace('\t', "    ");
        let lines: Vec<Vec<_>> = text
            .split('\n')
            .map(|line| line.chars().filter(|c| (' '..='~').contains(c)).collect())
            .collect();
        let width = lines.iter().map(Vec::len).max().unwrap_or(0) as i32 * 6;
        // Label bounds include glyph cells, not empty trailing lines. Leading
        // empty lines retain the initial zero top bound. Default spacing is 1.25.
        let bound_top = if lines.first().is_some_and(|line| !line.is_empty()) {
            -6
        } else {
            0
        };
        let bottom = lines
            .iter()
            .enumerate()
            .filter(|(_, line)| !line.is_empty())
            .map(|(line, _)| line as i32 * 15 + 6)
            .max()
            .unwrap_or(0);
        // Python round() uses ties-to-even, including half-pixel anchors.
        let half = |n: i32| n / 2 + i32::from(n % 4 == 3);
        let left = if centered { x - half(width * scale) } else { x };
        let top = y - bound_top * scale - half((bottom - bound_top) * scale);
        for (line, chars) in lines.iter().enumerate() {
            for (column, c) in chars.iter().enumerate() {
                let glyph = &FONT[(*c as usize - 32) * 12..][..12];
                for (gy, row) in glyph.iter().enumerate() {
                    for gx in 0..6 {
                        if row & (0x80 >> gx) != 0 {
                            for sy in 0..scale {
                                for sx in 0..scale {
                                    self.black(
                                        left + (column as i32 * 6 + gx) * scale + sx,
                                        top + (line as i32 * 15 - 6 + gy as i32) * scale + sy,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    fn hint(&mut self, text: &str, x: i32) {
        for y in 0..6 {
            self.black(x, 117 + y);
        }
        for inset in 0..5 {
            self.black(x - 4 + inset, 123 + inset);
            self.black(x + 4 - inset, 123 + inset);
        }
        self.label(text, 1, x + 9, 119, false);
    }
    pub fn screen(request: &RenderRequest, config: &Config) -> Self {
        let mut frame = Self::default();
        match &request.screen {
            Screen::Idle => {
                if request.battery & 0x80 != 0 {
                    frame.label("RECHARGE ME", 4, 148, 40, true);
                } else {
                    frame.label(&config.idle_title, 6, 148, 40, true);
                }
                frame.label(&config.idle_subtitle, 1, 148, 87, true);
            }
            Screen::Brewed { time, freshness } => {
                frame.label(&config.brewed_title, 2, 148, 13, true);
                frame.label(time, 6, 148, 54, true);
                frame.label(freshness, 1, 148, 99, true);
            }
        }
        frame.hint("set", 24);
        frame.hint("reset", 243);
        if request.battery & 0x7f != 0 {
            frame.label(
                &format!("battery < {}%", request.battery & 0x7f),
                1,
                148,
                119,
                true,
            );
        }
        frame
    }
    pub fn status(status: StartupStatus) -> Self {
        let mut frame = Self::default();
        frame.label(status.text(), status.scale() as i32, 148, 64, true);
        frame
    }
}

pub trait DisplayIo {
    fn command(&mut self, command: u8, data: &[u8]) -> Result<(), i32>;
    fn reset(&mut self) -> Result<(), i32>;
    fn busy(&self) -> bool;
    /// Bits 0/1: set/reset currently pressed.
    fn buttons(&self) -> u8;
    fn millis(&self) -> i64;
    fn delay(&mut self, milliseconds: u32);
    fn begin_capture(&mut self) -> Result<(), i32> {
        Ok(())
    }
    fn sample_capture(&mut self, capture: &mut Capture) {
        capture.sample(self.buttons());
    }
    fn end_capture(&mut self) -> Result<(), i32> {
        Ok(())
    }
}

/// CircuitPython's two-byte-length init format; only delay occupies the high bit.
pub fn sequence(io: &mut impl DisplayIo, mut bytes: &[u8]) -> Result<(), i32> {
    while !bytes.is_empty() {
        if bytes.len() < 3 {
            return Err(-2);
        }
        let command = bytes[0];
        let delay = bytes[1] & 0x80 != 0;
        let length = (usize::from(bytes[1] & 0x7f) << 8) | usize::from(bytes[2]);
        bytes = &bytes[3..];
        if bytes.len() < length + usize::from(delay) {
            return Err(-2);
        }
        io.command(command, &bytes[..length])?;
        bytes = &bytes[length..];
        if delay {
            io.delay(u32::from(bytes[0]));
            bytes = &bytes[1..];
        }
    }
    Ok(())
}

/// Mirror keypad.Keys' latest-press semantics while waiting for the controller.
#[derive(Default)]
pub struct Capture {
    previous: u8,
    ignore: u8,
    latest: Option<Button>,
}
impl Capture {
    pub fn new(ignore: Option<Button>) -> Self {
        Self {
            ignore: match ignore {
                Some(Button::Set) => 1,
                Some(Button::Reset) => 2,
                None => 0,
            },
            ..Self::default()
        }
    }
    pub fn sample(&mut self, pressed: u8) {
        self.ignore &= pressed; // ignored trigger becomes eligible only after release
        let edges = pressed & !self.previous & !self.ignore;
        if edges & 1 != 0 {
            self.latest = Some(Button::Set);
        }
        if edges & 2 != 0 {
            self.latest = Some(Button::Reset);
        }
        self.previous = pressed;
    }
    pub fn latest(&self) -> Option<Button> {
        self.latest
    }
}

pub fn refresh(
    io: &mut impl DisplayIo,
    frame: &Frame,
    mode: RefreshMode,
    fast: bool,
    offset: u8,
    ignore: Option<Button>,
) -> Result<Option<Button>, i32> {
    io.reset()?; // controller deep sleep can only be exited by a hardware reset
    sequence(
        io,
        match mode {
            RefreshMode::Standard if offset == 8 => STANDARD_FPC7519,
            RefreshMode::Standard => STANDARD,
            RefreshMode::Fast if fast => MONO_FAST,
            _ => MONO_FULL,
        },
    )?;
    let start = io.millis();
    while io.busy() {
        if io.millis() - start > 30000 {
            return Err(-1);
        }
        io.delay(10);
    }
    for plane in [0x24, 0x26] {
        io.command(0x44, &[offset / 8, offset / 8 + 15])?;
        io.command(0x45, &[0, 0, 0x27, 1])?;
        io.command(0x4e, &[offset / 8])?;
        io.command(0x4f, &[0, 0])?;
        io.command(plane, &frame.0)?;
    }
    io.command(0x20, &[])?;
    let start = io.millis();
    let mut capture = Capture::new(ignore);
    io.begin_capture()?;
    // Refresh-rate limiting is separate from Python's BUSY-only capture window.
    while io.busy() {
        io.sample_capture(&mut capture);
        if io.millis() - start > 30000 {
            let _ = io.end_capture();
            return Err(-1);
        }
        io.delay(50);
    }
    io.end_capture()?;
    io.command(0x10, &[1])?;
    io.delay(100);
    Ok(capture.latest())
}
