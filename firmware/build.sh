#!/usr/bin/env bash
# Invoke from the project root: devenv shell -- bash firmware/build.sh
set -euo pipefail
# IDF creates its own Python environment and rejects a nested devenv venv.
python_bin=$(dirname "$(readlink -f "$(command -v python3)")")
unset VIRTUAL_ENV
source "${ESP_EXPORT_FILE:-$HOME/export-esp.sh}"
export RUSTC
RUSTC=$(rustup which --toolchain esp rustc)
export PATH="$(dirname "$RUSTC"):$python_bin:$PATH"
cd "$(dirname "$0")"
cargo build --release --locked --target xtensa-esp32s2-espidf -Zbuild-std=std,panic_abort
