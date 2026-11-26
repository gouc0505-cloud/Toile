#!/bin/sh
# Toile: build (first time takes a few minutes) and run.
cd "$(dirname "$0")" || exit 1
if ! command -v cargo >/dev/null 2>&1; then
  echo "Rust is not installed. Get it from https://rustup.rs, then run this again."
  exit 1
fi
exec cargo run --release -p toile-app
