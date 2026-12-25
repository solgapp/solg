# Security

## Where this stands

- **No outside review.** The program has been checked only by its own tests: unit tests of the maths, end-to-end tests against Solana's real token programs in a local bank, and a replay of vectors produced by the TypeScript rules.
- **It cannot be changed.** It was deployed with no upgrade key. Nobody can replace it, pause it or fix it. A bug stays.
- **No admin.** There is no account and no instruction that changes a rule, a rate or a recipient.

Use it knowing all three.

## What the program refuses

- A coin whose supply is not exactly 500,000,000 with 9 decimals.
- A coin with a freeze key.
- A coin whose minter is anything other than its own pool address.
- A Token-2022 coin with any extension other than the metadata pointer and metadata. This rules out transfer taxes.
- Staked coins going to anyone but the staker, who must sign.

## Known properties

- A lone staker of a tiny amount receives a whole epoch's new coins. This follows from "all new coins go to stakers".
- An epoch with nothing staked issues nothing. The schedule's year still advances with time.
- Supply counts the 500M plus issuance and ignores coins that holders burn.
- Rounding dust that nobody is owed is never minted.
- Stake accounts are never closed, so their rent stays.

## Reporting a problem

Open an issue using the problem template, or for anything that should not be public yet message [@SOLG_app](https://x.com/SOLG_app) on X. Because the program cannot be changed, a report cannot lead to a patch of the deployed program. It can lead to a warning on the site and a corrected program at a new address.
