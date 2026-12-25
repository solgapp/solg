# Verify it yourself

Nothing here needs your wallet, your private key or this repository's word for it. Every check reads Solana directly.

You need the [Solana tools](https://docs.anza.xyz/cli/install) (`solana`, `spl-token`). For the scripted checks you need [Bun](https://bun.sh).

```sh
solana config set --url https://api.mainnet-beta.solana.com
```

## 1. The program

The Solana tool refuses to run `program` commands unless a key file exists, even for commands that sign nothing. Make an empty throwaway one. It never holds money and is never used to sign:

```sh
solana-keygen new --no-bip39-passphrase --silent -o throwaway.json
```

```sh
solana program show -k throwaway.json GnWUVUZL1jkb6NC19L6og33QnN3L4nZU7sq9vnpcdogc
```

| Line | Must read | Why it matters |
| --- | --- | --- |
| `Authority` | `none` | No upgrade key. The program can never be replaced, by anyone |
| `Owner` | `BPFLoaderUpgradeab1e11111111111111111111111` | It is an ordinary program |

Then compare the program on chain with the published build:

```sh
solana program dump -k throwaway.json GnWUVUZL1jkb6NC19L6og33QnN3L4nZU7sq9vnpcdogc onchain.so
head -c 108848 onchain.so | sha256sum
```

It must print `b6d373a3cf4b3fc8c80419c67e89c966d6119004308f7185fcee4fc0491e7f92`.

`head -c 108848` is there because Solana stores a program with spare room after it. The program itself is the first 108,848 bytes.

To check that this hash is really what the source in this repository compiles to, build it: [build.md](build.md).

## 2. A coin

One command runs every check below:

```sh
bun install
bun examples/check-coin.ts <coin address>
```

By hand:

```sh
spl-token display <coin address>
```

| Line | Must read | Why it matters |
| --- | --- | --- |
| `Program` | `TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb` | Token-2022 |
| `Decimals` | `9` | |
| `Supply` | `500000000000000000` plus what staking has minted, minus burns | 500,000,000 coins at launch |
| `Mint authority` | The coin's pool address, see below | Only the staking program can mint |
| `Freeze authority` | `(not set)` | Nobody can freeze a holder |
| `Extensions` | Metadata only. No `Transfer fees` | No tax |

A coin launched with **Burn** shows a supply 315,000,000 lower, because burned coins leave the supply.

The coin's pool address is derived from the coin address and the program, so nobody chose it and nobody holds a key for it:

```sh
solana find-program-derived-address GnWUVUZL1jkb6NC19L6og33QnN3L4nZU7sq9vnpcdogc string:pool pubkey:<coin address>
```

The address it prints must equal `Mint authority` above.

## 3. The staking pool

```sh
bun examples/read-pool.ts <coin address>
```

It prints the pool's epoch, supply, how much is staked, how much has been issued and how much has been minted.

| Must hold | Why |
| --- | --- |
| `minted` is never more than `issued` | Nothing is minted beyond the schedule |
| `supply` equals 500,000,000 plus `issued` | The schedule is the only source of new coins |
| The vault holds at least `principal` | Every staked coin is there |

Check the vault yourself:

```sh
solana find-program-derived-address GnWUVUZL1jkb6NC19L6og33QnN3L4nZU7sq9vnpcdogc string:vault pubkey:<coin address>
spl-token balance --address <vault address>
```

## 4. The liquidity

Open the coin's pool on Raydium or an explorer and find its liquidity token (LP mint). Then:

```sh
spl-token display <LP mint address>
```

`Supply` must read `0`. Liquidity can only be withdrawn by handing back liquidity tokens. When none exist, nobody can withdraw, the launcher included.

This does not stop trading. Anyone can still swap SOL in and out of the pool, and the price moves as they do.

## 5. What these checks do not tell you

- That the program has no bugs. It has not been reviewed by anyone outside this project. See [SECURITY.md](../SECURITY.md).
- What a coin is worth, or whether anyone will stake it.
- Who holds the 315,000,000 coins of a **Dev** launch after launch. They are unlocked and can be sold.
