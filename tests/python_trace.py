"""Executable Python oracle for Rust acceptance tests; never imports real hardware.

Only device/code.py makes application decisions. The existing regression harness
supplies RTC, ADC, network and display IO. Output is TSV, with text/RTC bytes hex.
"""
from test_coffeeclock import _FakeHarness


def main():
    for scenario in ("default", "custom"):
        h = _FakeHarness()
        mod = h.load_module()
        env = {"WIFI_SSID": "test-network", "WIFI_PASSWORD": "test-only-password",
               "UTC_OFFSET_MINUTES": "0"}
        if scenario == "custom":
            env.update(BREW_STAGE_1_MINUTES="15", BREW_STAGE_1_TEXT="warm",
                       BREW_STAGE_2_MINUTES="15", BREW_STAGE_2_TEXT="later tie",
                       BREW_RESET_MINUTES="0")
        draws = []
        original_render = mod.render_screen

        def render(screen, config, battery, use_fast=False, ignore_pin=None):
            has_brew, time, text = mod.screen_signature(screen, config)
            signature = f"brew|{time}|{text}" if has_brew else "idle"
            draws.append(f"{battery}:{int(use_fast)}:{signature.encode().hex()}")
            return original_render(screen, config, battery, use_fast, ignore_pin)

        mod.render_screen = render
        # Absolute offsets include backward corrections, overdue button wakes,
        # retry caps, refresh-time reset, same-minute restart and battery bands.
        steps = [(0, "cold", True, 4.2, False),
                 (60, "timer", True, 4.2, False),
                 (180, "set", False, 4.2, False),
                 (240, "set", False, 4.2, False),
                 (241, "set", False, 4.2, False),
                 (1442, "timer", False, 4.2, False),
                 (2642, "timer", False, 3.60, False),
                 (3842, "timer", False, 3.54, False),
                 (5042, "timer", False, 3.54, False),
                 (5100, "set", False, 4.2, True),
                 (6000, "set", False, 4.2, False),
                 (5900, "timer", False, 4.2, False),
                 (45000, "set", True, 4.2, False),
                 (45001, "timer", True, 4.2, False),
                 (45902, "timer", True, 4.2, False),
                 (47703, "timer", True, 4.2, False),
                 (51304, "timer", True, 4.2, False),
                 (58505, "timer", True, 4.2, False),
                 (65706, "timer", False, 4.2, False),
                 (65707, "reset", False, 4.2, False),
                 (65800, "cold", False, 4.2, False)]
        for offset, wake, fail, volts, follow in steps:
            h.now = 1_700_000_000 + offset
            h.ntp_should_fail = fail
            h.battery_volts = volts
            h.queued_events = [(1, True)] if follow else []
            if wake == "cold":
                alarm = None
            elif wake == "timer":
                alarm = h._modules["alarm.time"].TimeAlarm(monotonic_time=h.monotonic)
            else:
                pin = getattr(h._modules["board"], "BUTTON_A" if wake == "set" else "BUTTON_D")
                alarm = h._modules["alarm.pin"].PinAlarm(pin, value=False, pull=True)
            draws.clear()
            h.run_wake(mod, env, alarm)
            print(scenario, h.now, wake, int(fail), volts, int(follow),
                  h.sleep_memory[:19].hex(), h.sleep_duration(), h.wifi_connects,
                  len(h.refresh_log), ",".join(draws), sep="\t")


if __name__ == "__main__":
    main()
