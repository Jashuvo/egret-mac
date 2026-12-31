#!/bin/bash
# Runs Egret's tests. They make whole disks out of real files, so they take real room for a moment.
#
#   scripts/test.sh          the fixed tests: 12 GB while they run, a few seconds
#   scripts/test.sh chance   also disks made by chance, with every button pressed: 15 GB, a few minutes
#
# EGRET_TMP      where the made-up disks go (usual: /var/tmp). They are removed again.
# EGRET_ROUNDS   how many disks by chance, EGRET_SEED which ones
set -euo pipefail
cd "$(dirname "$0")/.."
export EGRET_TMP="${EGRET_TMP:-/var/tmp}"
free=$(df -Pk "$EGRET_TMP" | awk 'NR == 2 { print int($4 / 1000000) }')
need=15
if [ "${1:-}" = chance ]; then need=20; fi
if [ "$free" -lt "$need" ]; then
  echo "Only $free GB are free where $EGRET_TMP is, and these tests need $need." >&2
  echo "Set EGRET_TMP to a folder on a disk with more room." >&2
  exit 1
fi
cargo test --locked -p egret-core -- --test-threads=1
if [ "$(uname)" = Darwin ]; then cargo test --locked -p egret; fi
if [ "${1:-}" = chance ]; then
  cargo test --locked -p egret-core --test chance -- --ignored --test-threads=1
fi
