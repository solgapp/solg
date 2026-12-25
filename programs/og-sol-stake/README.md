# OG SOL stake

Staking and scheduled minting for coins launched in the OG SOL style: 500,000,000 coins at the start, then new coins
every two-day epoch at 8% a year, 15% less each year, never below 1.5%, all of it to stakers.

**On Solana mainnet since 25 Dec 2026** at `GnWUVUZL1jkb6NC19L6og33QnN3L4nZU7sq9vnpcdogc`, deployed with no upgrade key, so it
can never be replaced or fixed. **Not independently reviewed:** it has been checked only by this project's own tests.
The build on chain is 108,848 bytes, sha256 `b6d373a3cf4b3fc8c80419c67e89c966d6119004308f7185fcee4fc0491e7f92`
(Agave 4.4.2, platform tools v1.57). The build figures further down are from the earlier toolchain.

## Layout

- `src/math.rs` — the schedule in whole numbers (`year_rate`, `epoch_issuance`, `mul_div`).
- `src/state.rs` — the rules as a state machine with no accounts: `settle`, `stake`, `unstake`, `withdraw`, `claim`.
- `src/lib.rs` — the processor (native Solana, no framework): account checks, the coin check, token calls.
- `tests/e2e.rs` — the whole program against Solana's real token programs in a local bank (`solana-program-test`).
- `tests/vectors.rs` — replays `src/test/fixtures/og-stake-vectors.json`, which the site's TypeScript rules wrote.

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

## Known properties a reviewer and the owner should weigh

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

## Build and test-network deployment

- Build: `cargo-build-sbf --tools-version v1.52` (Agave 2.2.20; needs `rustup`). 25 Dec 2026: 129,944 bytes,
  sha256 `efab79cbcdc7e813dbe7c0db5484f0e42c1143f35f3430eb01f2e6d47afc149c`, the same from two separate builds.
- The compiled program passes `tests/e2e.rs` too: `OG_STAKE_SBF=1 SBF_OUT_DIR=$PWD/target/deploy cargo test --test e2e`.
  Largest instruction seen: 117,753 compute units (a claim that first settles 64 epochs).
- `scripts/og-stake-deploy/deploy.sh <rpc url>` does the whole deployment and refuses mainnet: derive the keys from the
  `OG_STAKE_DEPLOY_SEED` secret, build, check the deployer's balance (about 1 test SOL: 0.906 stays in the program),
  deploy, read the program back and compare it byte for byte with the build, then run
  `scripts/og-stake-deploy/rehearse.ts` (throwaway 500M coin, pool, stake, six refusals).
- Rehearsed end to end on a local `solana-test-validator` on 25 Dec 2026: passed.
- Devnet: not deployed. Program address there will be `C3gJo3ymUJu41ZuPZbeoeQ7nhHCf11NSRU1TtA3fNzwv`; the deployer
  `Bgyr4ifVHZ3ZuTUbT4YYF3HoYkuHHgxLjjSKeKn7hnyp` needs test SOL (the public airdrop refused this machine).
  After it succeeds, set `OG_STAKE_TEST_NETWORK.deployed` in `src/lib/og-stake.ts`.
- The test-network deployer is also the program's upgrade key there. Mainnet uses a separate key pair
  (`keys.ts <folder> mainnet`) and `deploy.sh <rpc> <folder> --mainnet`, which deploys with `--final`: no upgrade key,
  so the program can never be replaced or fixed. The owner waived the outside review and the test-network step on
  25 Dec 2026 15:29 UTC; the code has still been checked only by this project's own tests.
