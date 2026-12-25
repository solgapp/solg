# Contributing

## What can change and what cannot

The program on Solana mainnet has no upgrade key. Nothing merged here changes it. A change to `programs/og-sol-stake/src/` describes a new program that would have to be deployed at a new address.

Everything around it can change freely: the TypeScript code, the examples, the tests, the documents.

## Set up

You need [Rust](https://rustup.rs) and [Bun](https://bun.sh).

```sh
bun install
cd programs/og-sol-stake && cargo test
```

The first run builds a local Solana bank and takes a few minutes.

## Before opening a pull request

1. `cargo test` passes in `programs/og-sol-stake`.
2. `bun scripts/og-stake-vectors/run.ts` leaves `src/test/fixtures/og-stake-vectors.json` unchanged, unless your change is meant to change a rule.
3. If you changed a rule, you changed it in both `programs/og-sol-stake/src/` and `src/lib/og-stake.ts`, and committed the new vectors.
4. Every number written in a document is one you can show: from a test, from the source, or from Solana.
5. `CHANGELOG.md` has a line for it.

The same checks run on every pull request.

## Rules for the code

- Whole numbers only. No floating point in anything that decides an amount.
- Every division rounds down, so stakers together are never owed more than was issued.
- No admin, no pause, no instruction that changes a rule.
- No private keys, seed phrases or key files in the repository. `.gitignore` blocks `*-keypair.json` and `.env`; do not work around it.
- Code that builds a transaction does not sign or send it.

## Reporting a problem

Use the problem template under Issues. For something that could cost holders money, read [SECURITY.md](SECURITY.md) first.
