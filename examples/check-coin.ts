/**
 * Checks a coin against every rule the staking program enforces, reading Solana only.
 * Run: bun examples/check-coin.ts <coin address>
 */
import { ExtensionType, TOKEN_2022_PROGRAM_ID, TOKEN_PROGRAM_ID, getExtensionTypes, unpackMint } from "@solana/spl-token";
import { OG_STAKE_DECIMALS, OG_STAKE_GENESIS_UNITS, ogStakeShown } from "../src/lib/og-stake";
import { ogStakePool, ogStakeReadPool, ogStakeVault } from "../src/lib/og-stake-tx";
import { PROGRAM, address, connection } from "./common";

const mint = address(process.argv[2], "the coin");
const account = await connection.getAccountInfo(mint);
if (!account) {
  console.error("No such account on Solana.");
  process.exit(1);
}
const tokenProgram = [TOKEN_2022_PROGRAM_ID, TOKEN_PROGRAM_ID].find((id) => id.equals(account.owner));
if (!tokenProgram) {
  console.error("That address is not a coin.");
  process.exit(1);
}

const coin = unpackMint(mint, account, tokenProgram);
const poolAddress = ogStakePool(PROGRAM, mint);
const poolFound = await connection.getAccountInfo(poolAddress);
const pool = poolFound && poolFound.owner.equals(PROGRAM) ? ogStakeReadPool(poolFound.data) : null;
const allowed = [ExtensionType.MetadataPointer, ExtensionType.TokenMetadata];
const extras = getExtensionTypes(coin.tlvData).filter((type) => !allowed.includes(type));
const vault = pool ? BigInt((await connection.getTokenAccountBalance(ogStakeVault(PROGRAM, mint))).value.amount) : 0n;

const checks: [string, boolean, string][] = [
  ["9 decimals", coin.decimals === OG_STAKE_DECIMALS, String(coin.decimals)],
  ["Only its staking pool can mint", coin.mintAuthority?.equals(poolAddress) ?? false, coin.mintAuthority?.toBase58() ?? "nobody"],
  ["Nobody can freeze holders", coin.freezeAuthority === null, coin.freezeAuthority?.toBase58() ?? "nobody"],
  ["No transfer tax or other extension", extras.length === 0, extras.map((type) => ExtensionType[type]).join(", ") || "none"],
  ["Staking pool is open", pool !== null, poolAddress.toBase58()],
];
if (pool) {
  checks.push(
    ["Minted is within issued", pool.minted <= pool.issued, `${ogStakeShown(pool.minted)} of ${ogStakeShown(pool.issued)}`],
    ["Schedule supply is 500M plus issued", pool.supply === OG_STAKE_GENESIS_UNITS + pool.issued, ogStakeShown(pool.supply)],
    ["Supply on Solana is 500M plus minted, less burns", coin.supply <= OG_STAKE_GENESIS_UNITS + pool.minted, ogStakeShown(coin.supply)],
    ["Vault holds every staked coin", vault >= pool.principal, `${ogStakeShown(vault)} for ${ogStakeShown(pool.principal)} staked`],
  );
} else {
  checks.push(["Supply is exactly 500M", coin.supply === OG_STAKE_GENESIS_UNITS, ogStakeShown(coin.supply)]);
}

for (const [name, ok, seen] of checks) console.log(`${ok ? "PASS" : "FAIL"}  ${name}: ${seen}`);
const failed = checks.filter(([, ok]) => !ok).length;
console.log(failed ? `\n${failed} of ${checks.length} checks failed.` : `\nAll ${checks.length} checks passed.`);
process.exit(failed ? 1 : 0);
