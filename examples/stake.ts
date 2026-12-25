/**
 * Builds the one transaction a wallet signs to stake, unstake, take coins back or claim, and rehearses it on Solana.
 * Nothing is signed or sent: the transaction is printed for the wallet to sign.
 * Run: bun examples/stake.ts <stake|unstake|withdraw|claim> <coin address> <wallet address> [amount in coins]
 */
import { OG_STAKE_ACTIONS, ogStakePosition, ogStakeUnits, type OgStakeAction } from "../src/lib/og-stake";
import { ogStakeActionTransaction } from "../src/lib/og-stake-action";
import { ogStakeAccount, ogStakePool, ogStakeReadAccount, ogStakeReadPool } from "../src/lib/og-stake-tx";
import { PROGRAM, address, chainTime, connection } from "./common";

const action = process.argv[2] as OgStakeAction;
if (!OG_STAKE_ACTIONS.includes(action)) {
  console.error(`Start with one of: ${OG_STAKE_ACTIONS.join(", ")}.`);
  process.exit(1);
}
const mint = address(process.argv[3], "the coin");
const owner = address(process.argv[4], "the wallet");
const needsAmount = action === "stake" || action === "unstake";
const amount = needsAmount ? ogStakeUnits(process.argv[5] ?? "") : 0n;
if (needsAmount && !amount) {
  console.error("Give an amount in coins, such as 1000 or 0.5.");
  process.exit(1);
}

const found = await connection.getAccountInfo(ogStakePool(PROGRAM, mint));
const pool = found && found.owner.equals(PROGRAM) ? ogStakeReadPool(found.data) : null;
if (!pool) {
  console.error("That coin has no staking pool.");
  process.exit(1);
}
const stakeFound = await connection.getAccountInfo(ogStakeAccount(PROGRAM, mint, owner));
const stake = stakeFound ? ogStakeReadAccount(stakeFound.data) : null;

// A pool nobody has touched for more than 64 epochs needs extra Settle steps first. The position works that out.
const { settles } = ogStakePosition(pool, stake, await chainTime());
const { blockhash } = await connection.getLatestBlockhash();
const transaction = ogStakeActionTransaction({
  program: PROGRAM.toBase58(), mint: mint.toBase58(), owner: owner.toBase58(), action, amount: amount ?? 0n, settles, blockhash,
});

const rehearsal = await connection.simulateTransaction(transaction, { sigVerify: false });
console.log(rehearsal.value.err ? "Rehearsal: Solana would refuse this." : "Rehearsal: Solana would accept this.");
for (const line of rehearsal.value.logs ?? []) console.log(`  ${line}`);
console.log("\nUnsigned transaction (base64), for the wallet to sign:");
console.log(Buffer.from(transaction.serialize()).toString("base64"));
