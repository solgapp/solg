/**
 * Writes src/test/fixtures/og-stake-vectors.json from the TypeScript rules in src/lib/og-stake.ts.
 * The Rust program replays the same file (programs/og-sol-stake/tests/vectors.rs), so a difference between
 * the site's arithmetic and the program's fails a test on one side or the other. Run: bun scripts/og-stake-vectors/run.ts
 */
import { writeFileSync } from "node:fs";
import {
  OG_STAKE_EPOCH_SECONDS, OG_STAKE_GENESIS_UNITS, ogStakeClaim, ogStakeEpochIssuance, ogStakeNewAccount, ogStakeNewPool,
  ogStakeSettle, ogStakeStake, ogStakeUnstake, ogStakeWithdraw, ogStakeYearRate, type OgStakeAccount,
} from "../../src/lib/og-stake";

let seed = 0x2545f4914f6cdd1dn;
const next = () => {
  seed ^= (seed << 13n) & 0xffffffffffffffffn;
  seed ^= seed >> 7n;
  seed ^= (seed << 17n) & 0xffffffffffffffffn;
  return seed;
};

const rates = Array.from({ length: 14 }, (_, year) => ogStakeYearRate(BigInt(year)).toString());
const issuance = [0n, 1n, 181n, 182n, 363n, 364n, 1000n, 2001n, 2002n, 2003n, 50_000n].flatMap((epoch) =>
  [OG_STAKE_GENESIS_UNITS, OG_STAKE_GENESIS_UNITS * 3n + 777n, 1n, 123_456_789n].map((supply) => ({ supply: supply.toString(), epoch: epoch.toString(), issued: ogStakeEpochIssuance(supply, epoch).toString() })),
);

const pool = ogStakeNewPool(1_800_000_000n);
const stakes: OgStakeAccount[] = Array.from({ length: 5 }, ogStakeNewAccount);
const steps: { now: string; who: number; op: string; amount: string; result: string }[] = [];
let now = pool.startTs;
for (let i = 0; i < 1500; i++) {
  now += next() % ((OG_STAKE_EPOCH_SECONDS * 5n) / 4n);
  while (!ogStakeSettle(pool, now)) { /* catch up */ }
  const who = Number(next() % 5n), stake = stakes[who]!;
  const pick = next() % 5n;
  const op = pick < 2n ? "stake" : pick === 2n ? "unstake" : pick === 3n ? "withdraw" : "claim";
  let amount = 0n, result: string;
  try {
    if (op === "stake") { amount = 1n + (next() % (1n << (next() % 50n))); ogStakeStake(pool, stake, amount, now); result = "ok"; }
    else if (op === "unstake") { amount = 1n + (next() % (stake.active + (next() % 3n === 0n ? 5n : 0n) + 1n)); ogStakeUnstake(pool, stake, amount, now); result = "ok"; }
    else if (op === "withdraw") result = ogStakeWithdraw(pool, stake, now).toString();
    else result = ogStakeClaim(pool, stake, now).toString();
  } catch (error) { result = (error as Error).message; }
  steps.push({ now: now.toString(), who, op, amount: amount.toString(), result });
}
const text = (value: Record<string, bigint>) => Object.fromEntries(Object.entries(value).map(([key, v]) => [key, v.toString()]));
writeFileSync(
  new URL("../../src/test/fixtures/og-stake-vectors.json", import.meta.url),
  JSON.stringify({ rates, issuance, scenario: { startTs: pool.startTs.toString(), steps, pool: text(pool), stakes: stakes.map(text) } }) + "\n",
);
console.log(`${rates.length} rates, ${issuance.length} issuance vectors, ${steps.length} steps; minted ${pool.minted} of ${pool.issued} issued`);
