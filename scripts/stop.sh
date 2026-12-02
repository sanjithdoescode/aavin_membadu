#!/usr/bin/env bash
set -euo pipefail

pkill -f "aavin-membadu-backend" 2>/dev/null || true
pkill -f "vite.*5173" 2>/dev/null || true
echo "Stopped Aavin Membadu backend and frontend processes."
