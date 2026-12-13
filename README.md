# Coffeeclock

You walk up to the coffee pot. There's coffee in it. That's about all anyone can tell you.

Coffeeclock puts the brew time on an Adafruit MagTag 2025 Edition (SSD1680), so you can stop asking around.

- One button when you brew: Press **set** (leftmost button) and `PLEASE` becomes `BREWED AT` with the time and a freshness comment.
- Your own freshness jokes: The comments change as the coffee gets older. The clock goes back to the prompt when the brew expires (or when you press **reset**, the rightmost button).
- A clock you don't have to set: It syncs over Wi-Fi in the background without touching the display. After the first sync, it keeps time even if Wi-Fi goes out.
- The e-paper barely flashes when a message changes, and the MagTag goes back to deep sleep between updates.
- A heads-up before the battery runs out: The footer warns you first. When it's time to plug in, the idle screen says `RECHARGE ME`. If there's a brew on the screen, it stays there.

## Quickstart

1. Turn on the MagTag and plug it in with a USB-C data cable. You should see a `CIRCUITPY` drive with a `boot_out.txt` that says stable CircuitPython 10 or newer. If not, [flash CircuitPython](#connect-and-flash-circuitpython) first.
2. Copy [settings.example.toml](settings.example.toml) to `CIRCUITPY` as `settings.toml` and fill in your Wi-Fi details. Already have a `settings.toml`? Keep it and [check the Wi-Fi keys](#configuration).
3. With [Circup installed](#load-coffeeclock), run this from the project directory. Use the mount path your computer shows for `CIRCUITPY`:

   ```sh
   python deploy.py "<CIRCUITPY mount path>"
   ```

4. When you see `PLEASE` (or `RECHARGE ME` on a low battery), press **set**. You'll see `BREWED AT HH:MM` and a freshness message. Try **reset** to clear it, then unplug USB to run on battery.

## Configuration

The file to edit is `settings.toml` at the root of `CIRCUITPY`. Change what you want and reload; you don't have to run the deploy script again. Keep the file with your real Wi-Fi credentials out of Git.

### Wi-Fi and time

```toml
# Replace these with your 2.4 GHz network and password.
WIFI_SSID = "your-2.4-GHz-network"
WIFI_PASSWORD = "your-wifi-password"

# IANA time zone. Try "America/Los_Angeles" for Pacific time with automatic DST.
TZ = "Etc/UTC"

# Optional fixed offset in minutes east of UTC. Remove TZ to use it.
# Pacific standard time is -480; Pacific daylight time is -420.
# UTC_OFFSET_MINUTES = 0

# Hours between silent background NTP syncs (default: 12).
SYNC_INTERVAL_HOURS = 12
```

Leave both `TZ` and `UTC_OFFSET_MINUTES` out and you get UTC. If your old settings use `CIRCUITPY_WIFI_SSID` / `CIRCUITPY_WIFI_PASSWORD`, rename them to `WIFI_SSID` / `WIFI_PASSWORD`. CircuitPython sees those old keys and tries to get on Wi-Fi every time it wakes. We don't need to get on the network to tell you the coffee's getting old.

### Brew timer and messages

```toml
# Defaults, in minutes. Set BREW_RESET_MINUTES to 0 to turn off auto-reset.
BREW_STEP_MINUTES = 20
BREW_RESET_MINUTES = 80

# Example freshness stages. Keep numbering them 1, 2, 3, ...
# Leave out a _MINUTES key to space that stage by BREW_STEP_MINUTES.
BREW_STAGE_1_MINUTES = 0
BREW_STAGE_1_TEXT = "fresh & hot - peak flavor"
BREW_STAGE_2_MINUTES = 20
BREW_STAGE_2_TEXT = "still cozy - tasting notes intact"

# Optional prompt and header labels. Uncomment to override them.
# IDLE_TITLE = "PLEASE"
# IDLE_SUBTITLE = "press left button when you brew"
# BREWED_TITLE = "BREWED AT"
```

### Battery and display

```toml
# Show the footer below this estimated percentage (default: 20).
# Use 100 to show it whenever there's a reading, or 0 to hide it.
BATTERY_DISPLAY_PERCENT = 20

# Show RECHARGE ME on the idle screen at or below this percentage (default: 10).
BATTERY_RECHARGE_PERCENT = 10

# "fast" (default): fast SSD1680 OTP monochrome with periodic full clears.
# "mono": standard full monochrome. "standard": stock board.DISPLAY.
DISPLAY_REFRESH_MODE = "fast"
```

## Detailed setup

### Connect and flash CircuitPython

1. Turn on the MagTag and plug it in with a USB-C data cable. If you see a `CIRCUITPY` drive, back up anything you want to keep and check `boot_out.txt`. If it says you're already running stable CircuitPython 10 or newer for the MagTag, skip to [Load Coffeeclock](#load-coffeeclock).
2. Get the stable MagTag `.uf2` from the [CircuitPython MagTag download page](https://circuitpython.org/board/adafruit_magtag_2.9_grayscale/). The SSD1680 needs CircuitPython 10 or newer.
3. Double-tap **RESET** (next to the USB-C port). You should see `MAGTAGBOOT`. Check `INFO_UF2.TXT` there for TinyUF2 0.33.0 or newer. If it's older, or you never see `MAGTAGBOOT`, back up `CIRCUITPY` if you can and follow Adafruit's [TinyUF2 update](https://learn.adafruit.com/adafruit-magtag/update-tinyuf2-bootloader-for-circuitpython-10-4mb-boards-only) and [bootloader repair](https://learn.adafruit.com/adafruit-magtag/factory-reset) instructions. Reinstalling the bootloader erases the files on the board.
4. Copy the `.uf2` to `MAGTAGBOOT` and wait for the board to restart as `CIRCUITPY`. If it doesn't restart on its own, press **RESET** once. See Adafruit's [MagTag firmware installation guide](https://learn.adafruit.com/adafruit-magtag/circuitpython) for more detail.

### Load Coffeeclock

1. If you don't already have a `settings.toml` on `CIRCUITPY`, copy [settings.example.toml](settings.example.toml) over as `settings.toml`. Fill in the [Wi-Fi settings](#wi-fi-and-time) before you deploy.
2. Install Circup on your computer from the project directory. With Python 3.10 or newer, you can do that in a virtual environment ([Circup documentation](https://docs.circuitpython.org/projects/circup/en/stable/)):

   ```sh
   python3 -m venv .venv
   source .venv/bin/activate
   python -m pip install circup
   ```

   In Windows PowerShell, use `py -3 -m venv .venv` and `.\.venv\Scripts\Activate.ps1`, then run the same `pip install` command.

3. Run `deploy.py` with the path to `CIRCUITPY`. This replaces `code.py` (back it up first if you want it) and installs any missing time sync and time zone libraries.

   ```sh
   # Linux example
   python deploy.py "/media/$USER/CIRCUITPY"

   # macOS
   python deploy.py /Volumes/CIRCUITPY
   ```

   In Windows PowerShell, use `python deploy.py E:\` with the actual drive letter. If your drive is mounted somewhere else, use the path from your file manager.

4. CircuitPython usually reloads on its own. Once you see `PLEASE` (or `RECHARGE ME` if the battery is low), press **set**. You should see `BREWED AT HH:MM` and a freshness message, with minimal flash. Check that the message changes at the configured intervals and the brew clears on its own (if auto-reset is on). Try **reset** to clear it yourself.
5. Unplug USB and run on the LiPo battery to get actual hardware deep sleep (~250 µA). While you're connected to a computer over USB, CircuitPython simulates deep sleep so you can still use the drive and serial console.

## What happens between button presses

### Wake for work, not to check the time

Most of the time, the coffee just sits there. No reason for the MagTag to stay awake watching it.

We use ESP32-S2 deep sleep between events. A button can wake the MagTag anytime; otherwise it sets an alarm for the next brew change or NTP sync, whichever comes first. It keeps the brew time through deep sleep, but not through a full power cycle or a hardware reset.

Here's what can wake it once the clock has synced, and what it does before going back to sleep:

```mermaid
flowchart LR
    sleep[Deep sleep] -->|Button press| button[Set or clear brew]
    sleep -->|Freshness or expiry due| brew[Update brew state]
    sleep -->|NTP sync due| sync[Sync clock and turn Wi-Fi off]
    button --> screen[Check battery and redraw only if needed]
    brew --> screen
    sync --> screen
    screen --> sleep
```

Freshness updates leave Wi-Fi off. The clock gets its time at startup and then every `SYNC_INTERVAL_HOURS` (`12` by default). When a background sync finishes, it shuts Wi-Fi off again without asking the screen to redraw.

### Flash less, clear periodically

A new freshness comment doesn't need a full-screen flash. In `"fast"` mode, we use the SSD1680's fast OTP monochrome mode for regular updates (`board.DISPLAY.update_refresh_mode`) and still do a full monochrome clear every 10 updates.

### Check the battery while we're up anyway

With the default thresholds, you'll see `battery < 20%` in the footer below 20% estimated charge. At 10% or below, it changes to `battery < 10%` and the idle screen says `RECHARGE ME`. An active brew still shows the time and freshness. Plugging it in won't wake it just to update the display, and if there's no reading, there's no battery indicator.

## Troubleshooting

- Old app still on screen: Safely eject `CIRCUITPY` and press **RESET** once.
- `Waiting for network time`: Check the Wi-Fi settings and make sure the board can reach NTP servers over UDP port 123. Press either button to retry right away.

### Check the serial console

For sync messages, sleep durations, and errors, open the USB serial console at 115200 baud. You'll usually find it at `/dev/ttyACM0` on Linux, `/dev/cu.usbmodem*` on macOS, or a `COM` port on Windows. See [Adafruit's serial console guide](https://learn.adafruit.com/adafruit-magtag/connecting-to-the-serial-console) if you need help connecting.

## Native Rust port (separate from CircuitPython)

`src/` is the host-testable Rust core; `firmware/` is real ESP32-S2/MagTag
2025 firmware using ESP-IDF 5.5.5. The CircuitPython instructions above remain
valid; `device/code.py` and `deploy.py` are unchanged reference/fallback paths.
No attached board is required for these checks:

```sh
devenv shell -- cargo test --locked
devenv shell -- cargo test --manifest-path firmware/Cargo.toml --locked
devenv shell -- python -m unittest discover -s tests
devenv shell -- python -m unittest discover -s firmware/tests -p 'test_*.py'
```

Core acceptance tests include a live differential trace against the Python app
(mocked hardware only); firmware tests include complete Python-derived pixel
fixtures. See [firmware/README.md](firmware/README.md) for the cross-build,
private settings provisioning, and **later, explicit-port flashing** instructions.
Native installation changes the partition map and can destroy `CIRCUITPY`:
back up the existing app/settings first. Cross-compilation/linking is verified;
physical behavior is not. The embedded font currently supports visible ASCII,
not all CircuitPython Unicode extras.
