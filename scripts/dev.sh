#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MONGO_DBPATH="${MONGO_DBPATH:-$HOME/.local/share/aavin-mongodb}"
MONGOD_BIN="${MONGOD_BIN:-$(command -v mongod || echo "$HOME/.local/bin/mongod")}"

mkdir -p "$MONGO_DBPATH"

if ! pgrep -x mongod >/dev/null 2>&1; then
  echo "Starting MongoDB (dbpath: $MONGO_DBPATH)..."
  "$MONGOD_BIN" --dbpath "$MONGO_DBPATH" --bind_ip 127.0.0.1 --port 27017 --logpath "$MONGO_DBPATH/mongod.log" --fork
else
  echo "MongoDB already running."
fi

echo "Starting Rust Axum backend on http://127.0.0.1:8090..."
(
  cd "$ROOT_DIR/backend"
  cargo run --release
) &
BACKEND_PID=$!

echo "Starting Bun + Vite frontend on http://127.0.0.1:5173..."
(
  cd "$ROOT_DIR/frontend"
  bun run dev --host 127.0.0.1 --port 5173
) &
FRONTEND_PID=$!

cleanup() {
  echo "Stopping Aavin Membadu dev servers..."
  kill "$BACKEND_PID" "$FRONTEND_PID" 2>/dev/null || true
}
trap cleanup EXIT INT TERM

wait
