#!/usr/bin/env bash
# Builds, deploys and checks the OG SOL stake program. Mainnet only with --mainnet (owner go-ahead, 25 Dec 2026 15:29 UTC):
# there it deploys with --final (no upgrade key, cannot be replaced or fixed) and skips the throwaway-coin rehearsal.
# Needs: the current Agave tools on PATH (solana, cargo-build-sbf), rustup, bun, and OG_STAKE_DEPLOY_SEED in the environment.
# Usage: scripts/og-stake-deploy/deploy.sh <rpc url> [work folder outside the project, default /tmp/og-stake-deploy] [--mainnet]
# Every step was rehearsed on a local validator on 25 Dec 2026 (see programs/og-sol-stake/README.md).
set -euo pipefail
URL="${1:?rpc url, e.g. https://api.devnet.solana.com}"
WORK="${2:-/tmp/og-stake-deploy}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
MAINNET=5eykt4UsFv8P8NJdTREpY1vzqKqZKvdpKuc147dw2N9d

MODE="${3:-}"; NET=test; FINAL=""
if [ "$(solana -u "$URL" genesis-hash)" = "$MAINNET" ]; then
  [ "$MODE" = "--mainnet" ] || { echo "Refusing: this is mainnet. Pass --mainnet as the third argument."; exit 1; }
  NET=mainnet; FINAL="--final"
else
  [ "$MODE" != "--mainnet" ] || { echo "Refusing: --mainnet given but this is not mainnet."; exit 1; }
fi

# 1 · keys (public addresses only are printed)
bun "$ROOT/scripts/og-stake-deploy/keys.ts" "$WORK/keys" "$NET"
DEPLOYER="$WORK/keys/deployer.json"; PROGRAM_KEY="$WORK/keys/program.json"
PROGRAM_ID="$(solana-keygen pubkey "$PROGRAM_KEY")"

# 2 · build outside the project and record what was built
rm -rf "$WORK/src" && mkdir -p "$WORK/src/programs" "$WORK/src/src/test/fixtures"
cp -r "$ROOT/programs/og-sol-stake" "$WORK/src/programs/"
cp "$ROOT/src/test/fixtures/og-stake-vectors.json" "$WORK/src/src/test/fixtures/"
( cd "$WORK/src/programs/og-sol-stake" && cargo-build-sbf )
SO="$WORK/src/programs/og-sol-stake/target/deploy/og_sol_stake.so"
BUILT="$(sha256sum "$SO" | cut -d' ' -f1)"
echo "built $BUILT ($(stat -c %s "$SO") bytes)"

# 3 · the deployer needs about 1 test SOL
NEED=1.0   # measured: about 0.907 SOL for 129,944 bytes
HAVE="$(solana -u "$URL" balance "$DEPLOYER" | cut -d' ' -f1)"
echo "deployer $(solana-keygen pubkey "$DEPLOYER") holds $HAVE SOL"
awk -v h="$HAVE" -v n="$NEED" 'BEGIN { exit !(h >= n) }' || { echo "Send at least $NEED SOL to the deployer address above, then run this again."; exit 2; }

# 4 · deploy, then read the program back and compare it byte for byte with what was built
solana -u "$URL" -k "$DEPLOYER" program deploy "$SO" --program-id "$PROGRAM_KEY" $FINAL
solana -u "$URL" -k "$DEPLOYER" program dump "$PROGRAM_ID" "$WORK/onchain.so" > /dev/null
ONCHAIN="$(head -c "$(stat -c %s "$SO")" "$WORK/onchain.so" | sha256sum | cut -d' ' -f1)"
[ "$ONCHAIN" = "$BUILT" ] || { echo "MISMATCH: on chain $ONCHAIN, built $BUILT"; exit 3; }
echo "on chain matches the build: $ONCHAIN"
solana -u "$URL" -k "$DEPLOYER" program show "$PROGRAM_ID"

# 5 · exercise the deployed program with a throwaway coin
[ "$NET" = mainnet ] || ( cd "$ROOT" && bun scripts/og-stake-deploy/rehearse.ts "$URL" "$PROGRAM_ID" "$DEPLOYER" )
echo "DONE program $PROGRAM_ID sha256 $BUILT"
