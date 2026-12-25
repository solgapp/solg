/**
 * Prints a coin's staking pool, and one wallet's stake in it.
 * Run: bun examples/read-pool.ts <coin address> [wallet address]
 */
import { ogStakePosition, ogStakeShown } from "../src/lib/og-stake";
import { ogStakeAccount, ogStakePool, ogStakeReadAccount, ogStakeReadPool, ogStakeVault } from "../src/lib/og-stake-tx";
import { PROGRAM, address, chainTime, connection } from "./common";

const mint = address(process.argv[2], "the coin");
const owner = process.argv[3] ? address(process.argv[3], "the wallet") : null;

const poolAddress = ogStakePool(PROGRAM, mint);
const found = await connection.getAccountInfo(poolAddress);
const pool = found && found.owner.equals(PROGRAM) ? ogStakeReadPool(found.data) : null;
if (!pool) {
  console.log(`No staking pool for ${mint.toBase58()} (it would be at ${poolAddress.toBase58()}).`);
  process.exit(0);
}

const now = await chainTime();
const stakeFound = owner ? await connection.getAccountInfo(ogStakeAccount(PROGRAM, mint, owner)) : null;
const stake = stakeFound ? ogStakeReadAccount(stakeFound.data) : null;
const position = ogStakePosition(pool, stake, now);
const vault = await connection.getTokenAccountBalance(ogStakeVault(PROGRAM, mint));

console.log(`Pool            ${poolAddress.toBase58()}`);
console.log(`Opened          ${new Date(Number(pool.startTs) * 1000).toISOString()}`);
console.log(`Epoch           ${position.epoch} (ends ${new Date(Number(position.epochEndsAt) * 1000).toISOString()})`);
console.log(`Settled up to   epoch ${pool.epoch}`);
console.log(`Supply          ${ogStakeShown(pool.supply)}`);
console.log(`Issued          ${ogStakeShown(pool.issued)}`);
console.log(`Minted          ${ogStakeShown(pool.minted)}`);
console.log(`Staked          ${ogStakeShown(pool.principal)} (vault holds ${ogStakeShown(BigInt(vault.value.amount))})`);
console.log(`Earning now     ${ogStakeShown(position.poolEarning)}`);
console.log(`This epoch pays ${ogStakeShown(position.poolIssue)}`);

if (owner) {
  console.log(`\nWallet          ${owner.toBase58()}`);
  if (!stake) console.log("Never staked this coin.");
  console.log(`Earning         ${ogStakeShown(position.earning)}`);
  console.log(`Starts earning  ${ogStakeShown(position.starting)} (next epoch)`);
  console.log(`Unstaked        ${ogStakeShown(position.leaving)} (free next epoch)`);
  console.log(`Can take back   ${ogStakeShown(position.withdrawable)}`);
  console.log(`Can claim       ${ogStakeShown(position.claimable)}`);
}
