#!/usr/bin/env bash
# Workers Builds' build command (Workers & Pages › bloxkeep-bot › Settings › Build, root directory services/DiscordBot/rust):
#   bash build.sh
# Its image (Ubuntu 24.04, curl and build-essential, no Rust) gets the Rust below and worker-build, then builds the bot into
# build/ (index.js + the wasm); the deploy command, npx wrangler deploy, sends that (wrangler.toml's main). Locally:
# cargo install worker-build, then worker-build --release.
set -euo pipefail
RUST=1.99.1
WORKER_BUILD=0.9.0
if ! command -v cargo >/dev/null || [ "$(rustc --version | cut -d' ' -f2)" != "$RUST" ]; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain "$RUST" --target wasm32-unknown-unknown
fi
. "$HOME/.cargo/env"
rustup target add wasm32-unknown-unknown
if ! command -v worker-build >/dev/null || [ "$(worker-build --version)" != "$WORKER_BUILD" ]; then
  cargo install worker-build --version "$WORKER_BUILD" --locked
fi
worker-build --release
