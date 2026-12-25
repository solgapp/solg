# Build it yourself

The program on Solana mainnet was built with these tools. To get the same bytes, use the same ones.

| | |
| --- | --- |
| Agave (Solana tools) | 4.4.2 |
| Platform tools | v1.57 |
| Dependencies | Pinned by `programs/og-sol-stake/Cargo.lock` |
| Release profile | `overflow-checks = true`, `lto = "fat"`, `codegen-units = 1` |
| Result | 108,848 bytes, sha256 `b6d373a3cf4b3fc8c80419c67e89c966d6119004308f7185fcee4fc0491e7f92` |

## Build

```sh
sh -c "$(curl -sSfL https://release.anza.xyz/v4.4.2/install)"
export PATH="$HOME/.local/share/solana/install/active_release/bin:$PATH"

cd programs/og-sol-stake
cargo-build-sbf --tools-version v1.57
sha256sum target/deploy/og_sol_stake.so
```

## Compare with what is on chain

```sh
solana-keygen new --no-bip39-passphrase --silent -o throwaway.json   # the tool wants a key file to exist; it signs nothing
solana program dump -u mainnet-beta -k throwaway.json GnWUVUZL1jkb6NC19L6og33QnN3L4nZU7sq9vnpcdogc onchain.so
head -c "$(stat -c %s target/deploy/og_sol_stake.so)" onchain.so | sha256sum
```

Both hashes should be the one in the table.

The `Build check` workflow under Actions does exactly this on a clean machine. Anyone with a fork can run it.

If your hash differs, the usual causes are a different Agave or platform tools version, or a changed `Cargo.lock`. Compilers also write file paths into a program, so a build in a different folder can differ by those bytes. The check that never depends on your machine is the first one in [verify.md](verify.md): the hash of the program on chain.

## Run the compiled program through the tests

The end-to-end tests normally run the program as native code. To run the compiled program instead:

```sh
OG_STAKE_SBF=1 SBF_OUT_DIR=$PWD/target/deploy cargo test --test e2e
```

## After changing a rule

A rule lives in two places and both must change together:

1. `programs/og-sol-stake/src/` (Rust)
2. `src/lib/og-stake.ts` (TypeScript)

Then rewrite the vectors and run everything:

```sh
bun scripts/og-stake-vectors/run.ts
cd programs/og-sol-stake && cargo test
```

A changed program is a different program. It would live at a new address; the one on mainnet cannot be replaced.
