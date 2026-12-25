/**
 * The OG SOL launch blueprint as pure arithmetic: each launched coin has its own issuance and staking rules.
 * These coins are not backed by SOL: rewards are newly issued coins, split among stakers by stake.
 * Main $SOLG is a separate pump.fun coin. The page quotes these constants and the calculator computes from these functions.
 * Nothing here reads the chain, signs anything, or mints anything.
 */
import { inflationRateAtYear, yearsToFloor, type InflationSchedule } from "./sol-inflation";

/** SOLG's yearly rate: starts at 8%, keeps 85% of itself each year, never falls below 1.5%. */
export const SOLG_SCHEDULE: InflationSchedule = {
  label: "SOLG schedule",
  initial: 0.08,
  terminal: 0.015,
  disinflation: 0.15,
};

/** SOLG that exists at the start, before any is issued: the same 500 million Solana began with. */
export const SOLG_GENESIS_SUPPLY = 500_000_000;

/** An epoch is two days; a SOLG year is 182 of them. */
export const SOLG_EPOCH_DAYS = 2;
export const SOLG_EPOCHS_PER_YEAR = 182;

/** A new stake starts earning at the next epoch. */
export const SOLG_WARMUP_EPOCHS = 1;

/** An unstaked balance keeps earning until its epoch ends and is released at the next one. */
export const SOLG_COOLDOWN_EPOCHS = 1;

const wholeFromZero = (value: number, name: string) => {
  if (!Number.isFinite(value) || value < 0 || !Number.isInteger(value)) throw new Error(`${name} must be a whole number from 0 up`);
};

/** The slice of supply issued in one epoch. Epoch 0 is the first epoch of the schedule. */
export function solgEpochRate(epoch: number): number {
  wholeFromZero(epoch, "Epoch");
  return inflationRateAtYear(Math.floor(epoch / SOLG_EPOCHS_PER_YEAR), SOLG_SCHEDULE) / SOLG_EPOCHS_PER_YEAR;
}

/** New SOLG issued in one epoch for a given supply. */
export function solgEpochIssuance(supply: number, epoch: number): number {
  if (!Number.isFinite(supply) || supply < 0) throw new Error("Supply must be a number from 0 up");
  return supply * solgEpochRate(epoch);
}

/** One staker's part of an epoch's new SOLG: all of it goes to stakers, in proportion to stake. */
export function solgStakeReward(stake: number, totalStaked: number, issuance: number): number {
  if (![stake, totalStaked, issuance].every((value) => Number.isFinite(value) && value >= 0)) throw new Error("Amounts must be numbers from 0 up");
  if (stake > totalStaked) throw new Error("A stake cannot be larger than everything staked");
  if (totalStaked === 0) return 0;
  return (issuance * stake) / totalStaked;
}

/** What stakers earn a year when only part of the supply is staked: the fewer stakers, the more each one gets. */
export function solgStakerYield(rate: number, stakedShare: number): number {
  if (!Number.isFinite(rate) || rate < 0) throw new Error("The rate must be a number from 0 up");
  if (!(stakedShare > 0 && stakedShare <= 1)) throw new Error("The staked share must be above 0 and at most 1");
  return rate / stakedShare;
}

export type SolgGrowth = {
  /** What one staked SOLG has become, rewards restaked. */
  readonly stake: number;
  /** What the whole supply has become, as a multiple of where it started. */
  readonly supply: number;
  /** The part of the supply that is staked at the end. */
  readonly stakedShare: number;
};

/**
 * Epoch by epoch: new SOLG is issued on the whole supply and handed to stakers, who restake it.
 * A stake made at epoch 0 sits out the warm-up and earns from the epoch after.
 */
export function solgGrowth(epochs: number, stakedShare: number): SolgGrowth {
  wholeFromZero(epochs, "Epochs");
  if (!(stakedShare > 0 && stakedShare <= 1)) throw new Error("The staked share must be above 0 and at most 1");
  let stake = 1;
  let supply = 1;
  let staked = stakedShare;
  for (let epoch = 0; epoch < epochs; epoch++) {
    const issuance = solgEpochIssuance(supply, epoch);
    if (epoch >= SOLG_WARMUP_EPOCHS) stake *= 1 + issuance / staked;
    staked += issuance;
    supply += issuance;
  }
  return { stake, supply, stakedShare: staked / supply };
}

export type SolgProjection = {
  /** The balance if it was staked the whole time. */
  readonly staked: number;
  /** New SOLG issued to that stake. */
  readonly earned: number;
  /** How much of its slice of the supply an unstaked balance keeps (1 = all of it). */
  readonly heldSliceKept: number;
  /** How much of its slice of the supply a staked balance keeps. */
  readonly stakedSliceKept: number;
  /** The supply as a multiple of where it started. */
  readonly supplyMultiple: number;
};

/** A projection on the written rules, not a promise. */
export function solgProjection(amount: number, years: number, stakedShare: number): SolgProjection {
  if (!Number.isFinite(amount) || amount < 0) throw new Error("The balance must be a number from 0 up");
  wholeFromZero(years, "Years");
  const growth = solgGrowth(years * SOLG_EPOCHS_PER_YEAR, stakedShare);
  const staked = amount * growth.stake;
  return {
    staked,
    earned: staked - amount,
    heldSliceKept: 1 / growth.supply,
    stakedSliceKept: growth.stake / growth.supply,
    supplyMultiple: growth.supply,
  };
}

/** The first epoch issued at the floor rate: every epoch from here on mints at 1.5% a year. */
export const SOLG_FLOOR_EPOCH = yearsToFloor(SOLG_SCHEDULE) * SOLG_EPOCHS_PER_YEAR;

/**
 * The supply at the start of every epoch from 0 to `epochs`, on the written schedule.
 * Entry 0 is the starting supply; the difference between two neighbours is what that epoch mints.
 */
export function solgSupplySeries(epochs: number, genesis: number = SOLG_GENESIS_SUPPLY): number[] {
  wholeFromZero(epochs, "Epochs");
  if (!Number.isFinite(genesis) || genesis < 0) throw new Error("The starting supply must be a number from 0 up");
  const series = [genesis];
  for (let epoch = 0; epoch < epochs; epoch++) series.push(series[epoch]! + solgEpochIssuance(series[epoch]!, epoch));
  return series;
}
