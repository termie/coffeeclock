# Native MagTag 2025 firmware

A separate **ESP32-S2 / ESP-IDF 5.5.5** Rust application, consuming the root
`coffeeclock-core` crate. Not a simulator. The small C component provides IDF's
stable hardware APIs; Rust owns configuration, behavior, layout and SSD1680
command sequencing. `device/code.py` and `deploy.py` remain unchanged fallback.

## Host checks (no hardware)

Run from the checkout root:

```sh
devenv shell -- cargo test --manifest-path firmware/Cargo.toml --locked
devenv shell -- cargo clippy --manifest-path firmware/Cargo.toml --locked --features adapter-check --all-targets -- -D warnings
devenv shell -- python -m unittest discover -s firmware/tests -p 'test_*.py'
```

`adapter-check` type-checks the actual FFI adapter but does not link IDF or run it.
The normal host binary deliberately exits; it does not simulate a board.

## Cross-build, without a board

Required tools: Espressif's `esp` Rust toolchain (including rust-src/Xtensa
support), `espup`, `rustup`, `ldproxy`, CMake, Ninja, libclang and Python. The
root devenv supplies the native prerequisites. Install tools **via devenv**:

```sh
devenv shell -- cargo install --locked espup --version 0.19.0
devenv shell -- cargo install --locked ldproxy --version 0.3.5
devenv shell -- espup install --std --targets esp32s2 --toolchain-version 1.100.0.0
devenv shell -- bash firmware/build.sh
```

`ESP_EXPORT_FILE` may point to a non-default espup export file. `RUSTUP_HOME`
may select an isolated toolchain directory. `build.sh` selects Espressif's rustc
explicitly (the Nix default rustc cannot generate Xtensa code), avoids nesting
IDF's Python venv in devenv's venv, and has **no flash runner**.
IDF's managed downloads and build output live under ignored `firmware/.embuild/`
and `firmware/target/`. First builds require network access.

**NixOS:** upstream downloaded executables need a compatible ELF interpreter.
This checkout's build was completed by using `nix-patch-tools.sh` on the isolated
espup toolchain and IDF tool directories, with devenv's libstdc++/zlib search path.
For example, inside devenv:

```sh
devenv shell -- bash firmware/nix-patch-tools.sh /path/to/rustup/toolchains/esp firmware/.embuild/espressif/tools
```

IDF deletes a newly downloaded tool when its initial version probe cannot run.
If this happens, re-extract its cached archive in `.embuild/espressif/dist/` to
the destination reported in the build log, run the patch helper, and retry.
The verified set was xtensa-esp-elf **esp-14.2.0_20260121**, esp-clang
**esp-19.1.2_20250312**, CMake **3.30.2**, Ninja **1.12.1**, esp32ulp-elf
**2.38_20240113**, plus esp-rom-elfs **20241011** (data only). Tar archives
containing a top-level version directory (CMake) need `--strip-components=1`;
GCC/Clang/ULP retain their top-level tool directory. This is a manual Nix bootstrap,
not a promise that raw espup downloads run out of the box. No system loader or
Nix store file is changed. Python **3.14.10** successfully built this IDF version.

Successful output: `firmware/target/xtensa-esp32s2-espidf/release/coffeeclock-firmware`
(Tensilica Xtensa ELF). IDF also builds the bootloader and partition table inside
`target/.../build/esp-idf-sys/*/out/build/`. A full native installation requires
those artifacts, the application image and the dedicated settings partition.
**Do not flash this as a CircuitPython app update or use deploy.py for it.**
There is no automatic flashing runner; see the explicit later-installation commands below.

## Separate, offline settings provisioning

Native IDF does not expose a `CIRCUITPY` USB drive. Existing board/filesystem
settings are **not** read, changed or migrated automatically. Keep a private
local copy of the same flat TOML settings (see root `settings.example.toml`).
Build a separate 64-KiB NVS image containing namespace `coffeeclock`, blob
`settings`, for partition `cc_config` at **0x310000**:

```sh
# Use the IDF Python environment created by the cross-build; no device is used.
devenv shell -- firmware/.embuild/espressif/python_env/idf5.5_py3.14_env/bin/python \
  firmware/provision.py /private/path/settings.toml /private/path/coffeeclock-config.bin
```

The Python environment directory varies with Python version. `--idf` can select
another IDF checkout. The helper only generates an image; it never opens a serial
port. It refuses an existing output, creates mode-0600 output and private temporary
files, and does not echo TOML parse errors/credentials. Keep generated images and
real settings outside Git. **The image and NVS partition contain plaintext
credentials** (same trust model as settings.toml); no flash encryption is enabled.
The firmware never erases/formats NVS, never writes settings, and selects RAM-only
Wi-Fi credential storage. Missing settings show the existing Wi-Fi setup message;
malformed settings/storage errors stop without an erase or reset loop.

Switching from CircuitPython changes the flash partition map and can destroy its
filesystem; preserve a backup before any later, explicitly authorized installation.
App-only updates using this native partition map must preserve `cc_config`.

## Implemented hardware behavior

- Latched EXT1 A/D wake (15/11); Reset wins simultaneous wake; timer plus
  independent ANY_LOW wake, RTC pull-ups, five-second bounded release wait.
- RTC_DATA_ATTR's 19-byte version-4 state restored by the core only on deep sleep;
  RTC-backed UTC system clock and bundled IANA/DST timezone handling.
- Radio initialized only for sync. Association/DHCP wait ≤20 s; DNS/NTP wait
  ≤15 s via temporary immediate-mode IDF SNTP, deinitialized on every exit;
  Wi-Fi stopped/deinitialized afterward. No ongoing SNTP service.
- ADC1 channel 3/GPIO4, 13-bit/12-dB, calibrated two-sample voltage, divider ×2.
- 4-MHz mode-0 SPI35/36; DC7/CS8/RESET6/BUSY5; bidirectional-MOSI user-ID panel
  detection selects column offset 0/8 and original/tuned standard LUT. An IL0373
  is rejected rather than driven with SSD1680 commands.
- Rotation 270, both monochrome planes, original ASCII font/scales/positions,
  set/reset arrows at x=24/243. Exact mono full/fast sequences and stock standard
  LUTs. Hardware reset before each refresh; panel sleep afterward; bounded BUSY
  waits and latest refresh-time button capture. NeoPixels off, speaker undriven.
- Application logging is intentionally a no-op and IDF console/log output disabled;
  no USB-reader-dependent blocking.

## Validation limits

The Xtensa firmware was cross-compiled **and linked** here, without discovering,
connecting to or testing a board. Host tests establish rotation, hints, two-plane
command streams, waveform selection, held/latest buttons, bounded waits and
private provisioning. They do not establish real optical display quality,
physical orientation/offset, ADC accuracy, power consumption, radio operation or
RTC/wake reliability. Those need later authorized hardware validation.

The embedded font subset is visible ASCII; locale-specific non-ASCII terminalio
extras are not bundled. Unsupported characters are skipped, like missing Python
glyphs. Custom Unicode labels are therefore not full rendering parity. Button
capture uses a separate 20-ms IDF timer/key queue and a 50-ms display wait loop,
matching Python's default keypad scan interval; sub-scan pulses can still be missed.
Display failures stop rather than persisting a falsely successful draw. No
network or storage error is allowed to trigger automatic flash erasure.

Offline application-image conversion was also verified (this command does not
connect to a board):

```sh
devenv shell -- firmware/.embuild/espressif/python_env/idf5.5_py3.14_env/bin/python \
  -m esptool --chip esp32s2 elf2image --flash_size 4MB \
  --output /tmp/coffeeclock-firmware.bin \
  firmware/target/xtensa-esp32s2-espidf/release/coffeeclock-firmware
```

The resulting application image is approximately 1.9 MiB, within the 3-MiB app
partition. It contains no provisioned settings or credentials.

## Later installation — explicit authorization and port required

**These commands are documentation only; no flashing or device discovery was
performed.** Back up CircuitPython files/settings before switching firmware.
Use only the ESP32-S2 MagTag 2025 with SSD1680. Native firmware will not provide
`CIRCUITPY`; restoring CircuitPython requires reinstalling its firmware and
restoring your backup. Keep credentials/images outside the checkout.

After building and generating the private NVS image above, convert the linked
Rust application (not IDF's placeholder `libespidf.bin`) offline. From the root:

```sh
# Adjust the Python-version directory if needed.
IDF_PY=firmware/.embuild/espressif/python_env/idf5.5_py3.14_env/bin/python
ELF=firmware/target/xtensa-esp32s2-espidf/release/coffeeclock-firmware
APP=firmware/target/coffeeclock-firmware.bin
devenv shell -- "$IDF_PY" -m esptool --chip esp32s2 elf2image \
  --flash_mode dio --flash_freq 80m --flash_size 4MB --output "$APP" "$ELF"
```

For a **first native installation only**, later connect the backed-up board,
put it in ROM download mode (hold BOOT, tap RESET, release BOOT), and set `PORT`
to the port you explicitly identified. The following erases **only native runtime
NVS**, necessary because previous firmware may have left incompatible data there;
it is not an app-update step. Do not use automatic port selection or `erase_flash`.

```sh
PORT=/explicit/serial/port                 # replace; never leave unspecified
CONFIG=/private/path/coffeeclock-config.bin
BUILD=firmware/target/xtensa-esp32s2-espidf/release/build
devenv shell -- "$IDF_PY" -m esptool --chip esp32s2 --port "$PORT" \
  erase_region 0x9000 0x6000
devenv shell -- "$IDF_PY" -m esptool --chip esp32s2 --port "$PORT" \
  write_flash --flash_mode dio --flash_freq 80m --flash_size 4MB \
  0x1000 "$BUILD/bootloader.bin" \
  0x8000 "$BUILD/partition-table.bin" \
  0x10000 "$APP" \
  0x310000 "$CONFIG"
```

These addresses match `partitions.csv` and the built IDF flasher metadata.
Reset after installation. For subsequent app-only updates on **this exact native
partition map**, write only `0x10000 "$APP"` with the same explicit-port
`write_flash` command; do not erase NVS or rewrite settings/partitions. Updating
settings intentionally writes only `0x310000 "$CONFIG"`. Never apply this map
to a routine CircuitPython app update.

## Reference checks

Root `tests/python_trace.py` executes `device/code.py` for 42 wake cycles, and
the Rust acceptance suite compares RTC bytes, sleeps, radio calls, draw counts,
screen content, battery bands and fast/full choices. It covers retries, clock
jumps, equal/delayed stages, disabled expiry and refresh-time Reset. The remaining
Rust tests cover DST and other boundaries, but are not independent timezone
comparisons with Adafruit's bundled timezone database.

`tests/fixtures/*.bin` are complete 296×128 physical-RAM frame fixtures generated
by the Python app with **Adafruit_CircuitPython_Display_Text tag 3.3.4**, its real
`Label` implementation, and the bundled ASCII terminalio font. Only displayio
hardware primitives are stubbed. To regenerate, obtain that tagged library into
a temporary directory, then run:

```sh
devenv shell -- python firmware/tests/reference_frames.py /path/to/Display_Text
```

The idle/brew frames include multiline text, footer and button hints. A third
frame checks leading/trailing newlines and tabs. The actual library uses 15-pixel
line spacing, ties-to-even anchor rounding, four-space tab expansion, and bounds
from glyph cells (not empty trailing lines). Capture now stops when BUSY clears;
refresh-rate limiting remains separate in the hardware adapter.
