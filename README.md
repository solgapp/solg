# SOLG

[![tests](https://github.com/solgapp/solg/actions/workflows/tests.yml/badge.svg)](https://github.com/solgapp/solg/actions/workflows/tests.yml)

Solana started with 500,000,000 SOL. New SOL has been minted every epoch since, on a schedule written before launch: 8% a year, 15% less each year, never below 1.5%, [paid to the people who stake](https://docs.anza.xyz/implemented-proposals/ed_overview/ed_validation_client_economics/ed_vce_state_validation_protocol_based_rewards).

This is that launch, as a program any coin on Solana can use.

Site: [solg.app](https://solg.app) · X: [@SOLG_app](https://x.com/SOLG_app)

## Official $SOLG coin

Contract address: `53X3pVTCAg3CettXm9JFdKNpeQWJm7L2Y2D7Rezwso1g`

The official main coin is separate from coins launched through SOLG. This repository describes the launchpad staking program; its staking and tax rules do not automatically apply to the main coin.

## What is here

| Folder | What it is |
| --- | --- |
| `programs/og-sol-stake/` | The on-chain program: staking and scheduled minting. Native Rust, no framework |
| `programs/og-sol-stake/tests/` | The program against Solana's real token programs, and a replay of the vectors below |
| `src/lib/og-stake.ts` | The same rules in TypeScript, in whole numbers |
| `src/lib/og-stake-tx.ts`, `og-stake-action.ts` | Addresses and transactions for stake, unstake, take back and claim |
| `src/lib/solg.ts`, `sol-inflation.ts` | The schedule itself: rate by year, supply by epoch |
| `src/test/fixtures/` | Test vectors written by the TypeScript rules and replayed by the Rust program |
| `scripts/og-stake-deploy/` | Deploy, read the program back, compare it byte for byte, rehearse |
| `scripts/og-stake-vectors/` | Writes the vectors |
| `examples/` | Read a pool, check a coin, build a stake or claim transaction |
| `docs/` | [How it works](docs/how-it-works.md), [verify it yourself](docs/verify.md), [build it yourself](docs/build.md) |

It is not a fork of the Solana chain and it has no chain of its own. Coins launched with it are ordinary Solana coins. It is not connected to Solana Labs, the Solana Foundation or Anatoly Yakovenko.

## What a coin launched this way looks like

| Solana | Here |
| --- | --- |
| 500,000,000 SOL at genesis | 500,000,000 coins at launch, 9 decimals |
| 8% a year at the start | 8% a year at the start |
| Falls 15% each year | Falls 15% each year |
| Never below 1.5% | Never below 1.5% |
| About two-day epochs | Two-day epochs (172,800 seconds) |
| New coins go to validators and their stakers | All new coins go to stakers. There are no validators |
| No tax on transfers | No tax on buys, sells or transfers |
| The network can change its rules by vote | Nobody can change a rule. There is no admin |

## How it works

1. A coin is created with exactly 500M supply and no freeze key. The only address allowed to mint more is the coin's pool address in this program. That address has no private key.
2. Anyone can open the pool for such a coin. The program refuses a coin with any other supply, a freeze key, another minter, or a transfer tax.
3. Holders stake. Their coins move to the pool's vault and start earning from the next epoch.
4. Every two days an epoch ends. The program works out that epoch's new coins from the schedule and shares them between stakers by how much each has staked.
5. A staker claims. Only then are their coins minted, straight to their wallet.
6. Unstaked coins earn until the epoch ends and can be taken back from the next one. They only ever go back to the wallet that staked them.

One pool per coin at `["pool", mint]`, its vault at `["vault", mint]`, one account per staker at `["stake", pool, owner]`.

| # | Instruction | Who | What |
| --- | --- | --- | --- |
| 0 | Initialize | anyone | Opens the pool for a coin that passes the checks above |
| 1 | Settle | anyone | Settles up to 64 finished epochs |
| 2 | Stake | staker | Coins go to the vault and earn from the next epoch |
| 3 | Unstake | staker | Earns the current epoch, can be taken back from the next |
| 4 | Withdraw | staker | Sends the staker's unstaked coins back |
| 5 | Claim | staker | Mints what the staker is owed |

## What always holds

- Coins minted never exceed coins issued by the schedule, and supply is 500M plus what was issued.
- The vault holds at least what stakers put in.
- Staked coins only go back to their owner, who must sign.
- Every division rounds down, so stakers together are owed at most what was issued.

The rate is how fast the supply grows, not what one staker earns. A staker's share depends on how many coins are staked: if half the supply is staked, stakers earn about twice the rate.

## Check it yourself

The program is on Solana mainnet at [`GnWUVUZL1jkb6NC19L6og33QnN3L4nZU7sq9vnpcdogc`](https://solscan.io/account/GnWUVUZL1jkb6NC19L6og33QnN3L4nZU7sq9vnpcdogc).

```sh
solana-keygen new --no-bip39-passphrase --silent -o throwaway.json   # the tool wants a key file to exist; it signs nothing
solana program show -k throwaway.json GnWUVUZL1jkb6NC19L6og33QnN3L4nZU7sq9vnpcdogc
solana program dump -k throwaway.json GnWUVUZL1jkb6NC19L6og33QnN3L4nZU7sq9vnpcdogc onchain.so
head -c 108848 onchain.so | sha256sum
```

- `Authority` reads `none`: the program has no upgrade key and can never be replaced.
- The hash is `b6d373a3cf4b3fc8c80419c67e89c966d6119004308f7185fcee4fc0491e7f92`, 108,848 bytes, built with Agave 4.4.2 and platform tools v1.57.

More checks, including a launched coin's supply, minter and burned liquidity: [docs/verify.md](docs/verify.md). Building the program yourself: [docs/build.md](docs/build.md).

Run the tests:

```sh
cd programs/og-sol-stake
cargo test
```

The same tests run on every push and pull request.

## Use it from code

```sh
bun install
bun examples/read-pool.ts <coin address>
bun examples/check-coin.ts <coin address>
bun examples/stake.ts stake <coin address> <your wallet address> 1000
```

The examples read Solana and build unsigned transactions. They never ask for a private key. See [examples/](examples/README.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Changes are listed in [CHANGELOG.md](CHANGELOG.md).

## What it does not do

- It has not been reviewed by anyone outside this project. See [SECURITY.md](SECURITY.md).
- Because it cannot be replaced, a bug in it cannot be fixed.
- It does not set a coin's price, promise a return, or guarantee that anyone stakes.

## License

MIT. See [LICENSE](LICENSE).
