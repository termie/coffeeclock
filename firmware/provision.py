"""Build a private NVS settings image OFFLINE. Never discovers or writes a device."""
import argparse
import csv
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib


def generate(settings, output, idf):
    raw = settings.read_bytes()
    if not raw or len(raw) > 60000:
        raise ValueError("settings must contain 1..60000 bytes")
    tomllib.loads(raw.decode("utf-8"))
    tool = idf / "components/nvs_flash/nvs_partition_generator/nvs_partition_gen.py"
    if not tool.is_file():
        raise ValueError("ESP-IDF NVS generator not found; pass --idf")
    if output.exists():
        raise ValueError("output already exists; refusing to overwrite")
    with tempfile.TemporaryDirectory(prefix="coffeeclock-config-") as directory:
        directory = Path(directory)
        source = directory / "settings.toml"
        source.write_bytes(raw)
        source.chmod(0o600)
        csv_path = directory / "settings.csv"
        with csv_path.open("w", newline="") as stream:
            writer = csv.writer(stream)
            writer.writerows([
                ["key", "type", "encoding", "value"],
                ["coffeeclock", "namespace", "", ""],
                ["settings", "file", "binary", str(source)],
            ])
        image = directory / "config.bin"
        subprocess.run([sys.executable, str(tool), "generate", str(csv_path),
                        str(image), "0x10000"], check=True, capture_output=True)
        # O_EXCL prevents clobbering a file or following an existing symlink.
        with os.fdopen(os.open(output, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "wb") as stream:
            stream.write(image.read_bytes())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("settings", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--idf", type=Path, default=Path(__file__).resolve().parent /
                        ".embuild/espressif/esp-idf/v5.5.5")
    args = parser.parse_args()
    try:
        generate(args.settings, args.output, args.idf)
    except (ValueError, OSError, subprocess.CalledProcessError):
        # TOML parse errors can contain credential contents. Do not echo them.
        parser.exit(1, "Could not create settings image; check input, output and IDF environment.\n")
    print("Created private NVS image; no device accessed.")


if __name__ == "__main__":
    main()
