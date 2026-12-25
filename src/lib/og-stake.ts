/**
 * The OG SOL staking and minting program's rules, repeated in TypeScript with whole-number arithmetic.
 * The program itself is `programs/og-sol-stake` (Rust); both are checked against the same vectors in
 * `src/test/fixtures/og-stake-vectors.json`, so the site can show exactly what the program would mint.
 * Nothing here reads the chain, signs anything, or mints anything.
 */

export const OG_STAKE_DECIMALS = 9;
export const OG_STAKE_GENESIS_UNITS = 500_000_000n * 10n ** 9n;
export const OG_STAKE_EPOCH_SECONDS = 172_800n;
export const OG_STAKE_EPOCHS_PER_YEAR = 182n;
const RATE_SCALE = 1_000_000_000_000n;
const INITIAL_RATE = 80_000_000_000n;
const FLOOR_RATE = 15_000_000_000n;
const ACC_SCALE = 1_000_000_000_000n;
const U64_MAX = (1n << 64n) - 1n;
export const OG_STAKE_MAX_SETTLE_STEPS = 64n;

/** The yearly rate in parts per 10^12: 8%, keeping 85% of itself each year (rounded down), never below 1.5%. */
export function ogStakeYearRate(year: bigint): bigint {
  if (year < 0n) throw new Error("Year must be 0 or more");
  let rate = INITIAL_RATE;
  for (let done = 0n; done < year && rate > FLOOR_RATE; done++) rate = (rate * 85n) / 100n;
  return rate > FLOOR_RATE ? rate : FLOOR_RATE;
}

/** Raw units issued in one epoch for a supply, rounded down. */
export function ogStakeEpochIssuance(supply: bigint, epoch: bigint): bigint {
  if (supply < 0n || supply > U64_MAX || epoch < 0n) throw new Error("Out of range");
  const issued = (supply * ogStakeYearRate(epoch / OG_STAKE_EPOCHS_PER_YEAR)) / (RATE_SCALE * OG_STAKE_EPOCHS_PER_YEAR);
  const room = U64_MAX - supply;
  return issued < room ? issued : room;
}

export type OgStakePool = {
  startTs: bigint; epoch: bigint; supply: bigint; totalActive: bigint; activating: bigint; deactivating: bigint;
  acc: bigint; issued: bigint; minted: bigint; principal: bigint;
};
export type OgStakeAccount = {
  active: bigint; snap: bigint; pending: bigint; pendingEpoch: bigint; pendingAcc: bigint;
  cooling: bigint; coolingEpoch: bigint; coolingReward: bigint; withdrawable: bigint; owed: bigint;
};

export const ogStakeNewPool = (startTs: bigint): OgStakePool => ({
  startTs, epoch: 0n, supply: OG_STAKE_GENESIS_UNITS, totalActive: 0n, activating: 0n, deactivating: 0n, acc: 0n, issued: 0n, minted: 0n, principal: 0n,
});
export const ogStakeNewAccount = (): OgStakeAccount => ({
  active: 0n, snap: 0n, pending: 0n, pendingEpoch: 0n, pendingAcc: 0n, cooling: 0n, coolingEpoch: 0n, coolingReward: 0n, withdrawable: 0n, owed: 0n,
});

export const ogStakeEpochAt = (startTs: bigint, now: bigint): bigint => (now <= startTs ? 0n : (now - startTs) / OG_STAKE_EPOCH_SECONDS);
const epochIssue = (pool: OgStakePool) => (pool.totalActive === 0n ? 0n : ogStakeEpochIssuance(pool.supply, pool.epoch));
const epochDelta = (pool: OgStakePool) => (pool.totalActive === 0n ? 0n : (epochIssue(pool) * ACC_SCALE) / pool.totalActive);

/** Settles finished epochs, at most `maxSteps` of them. True when the pool has caught up with `now`. */
export function ogStakeSettle(pool: OgStakePool, now: bigint, maxSteps: bigint = OG_STAKE_MAX_SETTLE_STEPS): boolean {
  const target = ogStakeEpochAt(pool.startTs, now);
  let steps = 0n;
  while (pool.epoch < target) {
    if (pool.totalActive === 0n && pool.activating === 0n) { pool.epoch = target; break; }
    if (steps === maxSteps) return false;
    const issue = epochIssue(pool);
    pool.acc += epochDelta(pool);
    pool.supply += issue;
    pool.issued += issue;
    pool.totalActive = pool.totalActive + pool.activating - pool.deactivating;
    pool.activating = 0n;
    pool.deactivating = 0n;
    pool.epoch += 1n;
    steps += 1n;
  }
  return true;
}

function current(pool: OgStakePool, now: bigint) {
  if (pool.epoch !== ogStakeEpochAt(pool.startTs, now)) throw new Error("SettleFirst");
}

function sync(pool: OgStakePool, stake: OgStakeAccount) {
  stake.owed += (stake.active * (pool.acc - stake.snap)) / ACC_SCALE;
  stake.snap = pool.acc;
  if (stake.pending > 0n && stake.pendingEpoch < pool.epoch) {
    stake.owed += (stake.pending * (pool.acc - stake.pendingAcc)) / ACC_SCALE;
    stake.active += stake.pending;
    stake.pending = 0n;
  }
  if (stake.cooling > 0n && stake.coolingEpoch < pool.epoch) {
    stake.owed += stake.coolingReward;
    stake.withdrawable += stake.cooling;
    stake.cooling = 0n;
    stake.coolingReward = 0n;
  }
}

/** A new stake starts earning at the next epoch. */
export function ogStakeStake(pool: OgStakePool, stake: OgStakeAccount, amount: bigint, now: bigint): void {
  current(pool, now);
  if (amount <= 0n) throw new Error("ZeroAmount");
  sync(pool, stake);
  stake.pending += amount;
  stake.pendingEpoch = pool.epoch;
  stake.pendingAcc = pool.acc + epochDelta(pool);
  pool.activating += amount;
  pool.principal += amount;
}

/** An unstaked amount earns the epoch it was unstaked in and can be withdrawn from the next one. */
export function ogStakeUnstake(pool: OgStakePool, stake: OgStakeAccount, amount: bigint, now: bigint): void {
  current(pool, now);
  if (amount <= 0n) throw new Error("ZeroAmount");
  sync(pool, stake);
  if (amount > stake.active) throw new Error("NotEnoughActive");
  stake.active -= amount;
  stake.cooling += amount;
  stake.coolingEpoch = pool.epoch;
  stake.coolingReward += (amount * epochDelta(pool)) / ACC_SCALE;
  pool.deactivating += amount;
}

/** The staked coins that go back to the staker. */
export function ogStakeWithdraw(pool: OgStakePool, stake: OgStakeAccount, now: bigint): bigint {
  current(pool, now);
  sync(pool, stake);
  const amount = stake.withdrawable;
  if (amount === 0n) throw new Error("NothingToWithdraw");
  pool.principal -= amount;
  stake.withdrawable = 0n;
  return amount;
}

/** The new coins minted to the staker. Never more, in total, than the pool has issued. */
export function ogStakeClaim(pool: OgStakePool, stake: OgStakeAccount, now: bigint): bigint {
  current(pool, now);
  sync(pool, stake);
  const amount = stake.owed;
  if (amount === 0n) throw new Error("NothingToClaim");
  if (pool.minted + amount > pool.issued) throw new Error("Invariant");
  pool.minted += amount;
  stake.owed = 0n;
  return amount;
}

/** The compiled program that is on Solana mainnet (25 Dec 2026): built with the current tools, read back byte for byte. */
export const OG_STAKE_BUILD = { sha256: "b6d373a3cf4b3fc8c80419c67e89c966d6119004308f7185fcee4fc0491e7f92", bytes: 108_848, tools: "Agave 4.4.2, platform tools v1.57" } as const;

/**
 * Solana's public test network (devnet). `programId` is where the program will live there and `deployer` is the
 * address that pays for it in test SOL; `deployed` turns true only after `scripts/og-stake-deploy/deploy.sh`
 * has finished there and read the program back as the build above.
 */
export const OG_STAKE_TEST_NETWORK = { name: "Solana devnet", programId: "C3gJo3ymUJu41ZuPZbeoeQ7nhHCf11NSRU1TtA3fNzwv", deployer: "Bgyr4ifVHZ3ZuTUbT4YYF3HoYkuHHgxLjjSKeKn7hnyp", deployed: false } as const;

/**
 * Solana mainnet. `programId` is where the program will live and `deployer` pays for it in real SOL (the owner sends
 * it; the site funds nothing). `OG_STAKE_STATUS.programId` is set only after `deploy.sh --mainnet` has finished and
 * read the program back as the build above. The owner dropped the test-network step on 25 Dec 2026 15:29 UTC.
 */
export const OG_STAKE_MAINNET = { programId: "GnWUVUZL1jkb6NC19L6og33QnN3L4nZU7sq9vnpcdogc", deployer: "hjA6V4jGXjay6kSF9GPikusCdCkJvZwEKqsNsQXMJyh" } as const;

/** Where the program really stands. Change a field only when the thing it names has happened and can be shown. */
export type OgStakeStatus = {
  /** The program's address on Solana mainnet, once deployed there. */
  readonly programId: string | null;
  /** A published report by a reviewer outside this project, if one ever exists. Not required: the owner waived it on 25 Dec 2026 15:29 UTC. Never fill it in without a real report. */
  readonly review: { readonly reviewer: string; readonly reportUrl: string; readonly codeHash: string } | null;
  /** The program read back from mainnet matched the tested build (`OG_STAKE_BUILD`) byte for byte. */
  readonly buildVerified: boolean;
  /** Nobody can replace the deployed program (its upgrade key is given up or held by several independent signers). */
  readonly upgradeLocked: boolean;
  /** The owner switched funded launches on (25 Dec 2026 15:29 UTC: "just turn it on ... go live everything"). */
  readonly ownerApproved: boolean;
};

export const OG_STAKE_STATUS: OgStakeStatus = { programId: OG_STAKE_MAINNET.programId, review: null, buildVerified: true, upgradeLocked: true, ownerApproved: true };

/** Why funded, inflationary launches must stay locked. Empty only when every condition is met. */
export function ogStakeProblems(status: OgStakeStatus = OG_STAKE_STATUS): string[] {
  const problems: string[] = [];
  if (!status.programId) problems.push("The staking and minting program is not on Solana mainnet yet.");
  if (!status.buildVerified) problems.push("The deployed program has not been matched to the tested build.");
  if (!status.upgradeLocked) problems.push("The program could still be replaced after deployment.");
  if (!status.ownerApproved) problems.push("The owner has not switched funded launches on.");
  return problems;
}

/** Coins as a person types them ("1,250.5") in raw units. Null unless it is a positive amount with at most nine decimals. */
export function ogStakeUnits(text: string): bigint | null {
  const match = /^(\d{1,12})(?:\.(\d{1,9}))?$/.exec(text.replace(/,/g, "").trim());
  if (!match) return null;
  const units = BigInt(match[1] ?? "0") * 10n ** 9n + BigInt((match[2] ?? "").padEnd(9, "0"));
  return units > 0n && units <= U64_MAX ? units : null;
}

/** Raw units as plain coins, exact, without trailing zeros ("1250.5"). */
export function ogStakeCoins(units: bigint): string {
  const whole = units / 10n ** 9n, part = (units % 10n ** 9n).toString().padStart(9, "0").replace(/0+$/, "");
  return part ? `${whole}.${part}` : `${whole}`;
}

/** Raw units for people to read: exact, with thousands separators ("1,250.5"). */
export const ogStakeShown = (units: bigint): string => { const [whole = "0", part] = ogStakeCoins(units).split("."); return whole.replace(/\B(?=(\d{3})+$)/g, ",") + (part ? `.${part}` : ""); };

/** What a staker can do from the site. */
export const OG_STAKE_ACTIONS = ["stake", "unstake", "withdraw", "claim"] as const;
export type OgStakeAction = (typeof OG_STAKE_ACTIONS)[number];
/** Extra Settle calls one transaction may carry. Each catches the pool up by 64 epochs (128 days). */
export const OG_STAKE_MAX_SETTLES = 6;

export type OgStakePosition = {
  /** The epoch the clock is in, and when it ends (unix seconds). */
  epoch: bigint; epochEndsAt: bigint;
  /** Separate Settle calls the pool needs before any action can run (0 unless it is more than 64 epochs behind). */
  settles: number;
  /** Earning now · starts earning next epoch · unstaked, still earning until this epoch ends · free to take back · new coins owed. */
  earning: bigint; starting: bigint; leaving: bigint; withdrawable: bigint; claimable: bigint;
  /** Everyone's stake earning this epoch, and the new coins this epoch issues to it. */
  poolEarning: bigint; poolIssue: bigint;
};

/**
 * Where a pool and one staker stand at `now`, worked out exactly as the program would on its next call.
 * Reads copies: neither argument is changed. `stake` is null for a wallet that never staked this coin.
 */
export function ogStakePosition(poolNow: OgStakePool, stakeNow: OgStakeAccount | null, now: bigint): OgStakePosition {
  const pool = { ...poolNow }, stake = stakeNow ? { ...stakeNow } : ogStakeNewAccount();
  let settles = 0;
  while (!ogStakeSettle(pool, now)) settles++;
  sync(pool, stake);
  const epoch = ogStakeEpochAt(pool.startTs, now);
  return {
    epoch, epochEndsAt: pool.startTs + (epoch + 1n) * OG_STAKE_EPOCH_SECONDS, settles,
    earning: stake.active, starting: stake.pending, leaving: stake.cooling, withdrawable: stake.withdrawable, claimable: stake.owed,
    poolEarning: pool.totalActive, poolIssue: epochIssue(pool),
  };
}
