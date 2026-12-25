# Examples

Small scripts that talk to the program on Solana mainnet. None of them asks for a private key, signs or sends anything.

```sh
bun install
```

| Script | What it does |
| --- | --- |
| `bun examples/read-pool.ts <coin> [wallet]` | Prints a coin's staking pool, and one wallet's stake if you give one |
| `bun examples/check-coin.ts <coin>` | Checks a coin against every rule the program enforces |
| `bun examples/stake.ts <stake\|unstake\|withdraw\|claim> <coin> <wallet> [amount]` | Builds the unsigned transaction, rehearses it on Solana and prints it |

Set `RPC_URL` to use your own Solana endpoint. The public one is slow and limits requests.

`stake.ts` prints the transaction as base64. To send it, the wallet named in the command has to sign it. Any Solana wallet library can do that: decode it with `VersionedTransaction.deserialize`, sign, send.
