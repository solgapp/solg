# How it works

From an empty wallet to newly minted rewards, in order.

```mermaid
flowchart TD
    A[Launch: 500,000,000 coins created<br/>Token-2022, 9 decimals, no freeze key, no transfer tax] --> B[185,000,000 coins + SOL<br/>open a Raydium pool]
    B --> C[Liquidity tokens burned<br/>the pool's liquidity can never be withdrawn]
    A --> D{The other 315,000,000}
    D -->|Dev| E[Sent to the launcher's wallet<br/>unlocked]
    D -->|Burn| F[Burned at launch]
    A --> G[Minting right handed to the coin's pool address<br/>in the staking program. No private key exists for it]
    G --> H[Holders stake<br/>coins move to the pool's vault]
    H --> I[Every two days an epoch ends<br/>the schedule sets that epoch's new coins]
    I --> J[New coins are shared between stakers<br/>by how much each has staked]
    J --> K[A staker claims<br/>only then are their coins minted, to their wallet]
    H --> L[Unstake: earns until the epoch ends<br/>can be taken back from the next one]
```

## The launch

| Step | What happens | Who can undo it |
| --- | --- | --- |
| Coin | 500,000,000 coins are minted once | Nobody |
| Pool | 185,000,000 coins (37%) and the launcher's SOL open a Raydium pool | Nobody: the liquidity tokens are burned |
| The other 315,000,000 | **Dev**: sent to the launcher, unlocked. **Burn**: destroyed | Burn cannot be undone |
| Minter | The only address that can mint more is the coin's pool address in the staking program | Nobody |
| Tax | None. The staking program refuses a coin with a transfer tax | Nobody |

Trading in the Raydium pool pays Raydium's own pool fee. The coin itself takes nothing on a buy, a sell or a transfer.

The launch is done by the site at [solg.app](https://solg.app). This repository holds the staking and minting program and the code that talks to it. A coin made any other way works too, as long as it passes the program's checks.

## The schedule

| | |
| --- | --- |
| Starting rate | 8% a year |
| Each year | 15% lower than the year before |
| Floor | 1.5% a year, reached in year 11 |
| Epoch | 172,800 seconds (two days), 182 to a year |
| An epoch's new coins | `supply × year's rate ÷ 182`, rounded down |

| Year | Rate |
| --- | --- |
| 0 | 8.00% |
| 1 | 6.80% |
| 2 | 5.78% |
| 3 | 4.91% |
| 5 | 3.55% |
| 8 | 2.18% |
| 11 and after | 1.50% |

The rate is how fast the supply grows. It is not what one staker earns: that depends on how much is staked. If a quarter of the supply is staked, stakers earn about four times the rate. If nothing is staked in an epoch, that epoch issues nothing.

## Staking, epoch by epoch

| When | What |
| --- | --- |
| Stake during epoch N | Coins move to the vault. They earn from epoch N+1 |
| Epoch ends | Anyone can settle it. Up to 64 finished epochs are settled in one call |
| Claim | Mints what the staker is owed so far, to their own wallet |
| Unstake during epoch N | Still earns epoch N. Can be taken back from epoch N+1 |
| Take back | Returns the coins to the wallet that staked them, and only to it |

## Accounts

| Account | Address | Holds |
| --- | --- | --- |
| Pool | `["pool", mint]` | Epoch, supply, totals, reward per staked coin |
| Vault | `["vault", mint]` | The staked coins |
| Stake | `["stake", pool, owner]` | One staker's coins and what they are owed |

There is no admin account, no pause, and no instruction that changes a rate, a rule or a recipient.

## Where each rule lives

| Rule | Rust | TypeScript |
| --- | --- | --- |
| Rate by year, new coins by epoch | `programs/og-sol-stake/src/math.rs` | `src/lib/og-stake.ts` |
| Settle, stake, unstake, take back, claim | `programs/og-sol-stake/src/state.rs` | `src/lib/og-stake.ts` |
| Account and coin checks, token calls | `programs/og-sol-stake/src/lib.rs` | |
| Addresses, instructions, account readers | | `src/lib/og-stake-tx.ts` |

The two sides are held together by `src/test/fixtures/og-stake-vectors.json`: 1,500 random steps written by the TypeScript rules and replayed by the Rust program. If they disagree on one number, a test fails.
