# OG SOL stake

Staking and scheduled minting for coins launched in the OG SOL style: 500,000,000 coins at the start, then new coins
every two-day epoch at 8% a year, 15% less each year, never below 1.5%, all of it to stakers.

**On Solana mainnet since 25 Dec 2026** at `GnWUVUZL1jkb6NC19L6og33QnN3L4nZU7sq9vnpcdogc`, deployed with no upgrade key, so it
can never be replaced or fixed. **Not independently reviewed:** it has been checked only by this project's own tests.
The build on chain is 108,848 bytes, sha256 `b6d373a3cf4b3fc8c80419c67e89c966d6119004308f7185fcee4fc0491e7f92`
(Agave 4.4.2, platform tools v1.57).

## Layout

- `src/math.rs` — the schedule in whole numbers (`year_rate`, `epoch_issuance`, `mul_div`).
- `src/state.rs` — the rules as a state machine with no accounts: `settle`, `stake`, `unstake`, `withdraw`, `claim`.
- `src/lib.rs` — the processor (native Solana, no framework): account checks, the coin check, token calls.
- `tests/e2e.rs` — the whole program against Solana's real token programs in a local bank (`solana-program-test`).
- `tests/vectors.rs` — replays `src/test/fixtures/og-stake-vectors.json`, which the TypeScript rules wrote.

## Accounts and instructions

One pool per coin at `["pool", mint]`, its vault at `["vault", mint]`, one stake account per staker at
`["stake", pool, owner]`. There is no admin account and no instruction that changes a rule.

| # | Instruction | Who | What |
|---|---|---|---|
| 0 | Initialize | anyone | Only for a coin with exactly 500M supply, 9 decimals, no freeze key, whose sole minter is already the pool address, and (Token-2022) no extension other than metadata pointer and metadata. |
| 1 | Settle | anyone | Settles up to 64 finished epochs. |
| 2 | Stake(amount) | staker | Coins go to the vault and earn from the next epoch. |
| 3 | Unstake(amount) | staker | Earns the current epoch, withdrawable from the next. |
| 4 | Withdraw | staker | Sends the staker's unstaked coins back. |
| 5 | Claim | staker | Mints what the staker is owed. |

## What must always hold

1. `minted <= issued`, and `supply == 500M + issued` (checked on every claim; rewards are minted only at claim).
2. The vault holds at least `principal`, and `principal` equals the sum of every staker's coins.
3. Staked coins only ever go back to the stake account's owner, who must sign.
4. All divisions round down: stakers together are owed at most what was issued.
5. Stake is constant inside an epoch, so an epoch's reward per coin is known when a stake or unstake happens.

## Known properties

- A lone staker of a tiny amount receives the whole epoch's issuance. This follows from "all new coins go to stakers".
- An epoch with no stake issues nothing; the schedule's year still advances with time.
- `supply` counts genesis plus issuance and ignores burns by holders.
- Unclaimed rounding dust is never minted.
- Stake accounts are never closed (their rent stays).
- Deployment decides the upgrade authority; the program itself cannot enforce that.

## Running the tests

`cargo test` in this folder (first build of the local bank takes a few minutes).
Status, 25 Dec 2026: 15 unit tests, 3 end-to-end tests and the vector replay pass.
After changing a rule, change it in `src/lib/og-stake.ts` too and run `bun scripts/og-stake-vectors/run.ts`.

## Build and deployment

- Build: `cargo-build-sbf --tools-version v1.57` with Agave 4.4.2. Pinned tools, exact commands and how to compare the
  result with the program on chain are in [docs/build.md](../../docs/build.md).
- The compiled program passes `tests/e2e.rs` too: `OG_STAKE_SBF=1 SBF_OUT_DIR=$PWD/target/deploy cargo test --test e2e`.
- `scripts/og-stake-deploy/deploy.sh <rpc url> <work folder> [--mainnet]` does a whole deployment: derive the keys from
  the `OG_STAKE_DEPLOY_SEED` environment variable, build, check the deployer's balance, deploy, read the program back
  and compare it byte for byte with the build. Off mainnet it then runs `scripts/og-stake-deploy/rehearse.ts`
  (throwaway 500M coin, pool, stake, six refusals).
- Mainnet was deployed with `--final`: no upgrade key, so the program can never be replaced or fixed. It was not
  deployed to a public test network first; the deployment was rehearsed on a local validator.
