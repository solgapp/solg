/**
 * Solana's issued-SOL schedule as pure arithmetic.
 * The page quotes these numbers and the calculator computes from them, so a visitor
 * can check the table against the same rule the site uses.
 * Nothing here reads the chain, signs anything, or moves funds.
 */

/** SOL created at genesis, before the inflation schedule began. */
export const SOL_GENESIS_SUPPLY = 500_000_000;

/** The rate the schedule started at. */
export const SOL_INITIAL_INFLATION = 0.08;

/** The rate the schedule never falls below. Solana has no maximum supply, so issuance never stops. */
export const SOL_TERMINAL_INFLATION = 0.015;

/** The original yearly cut: each year the rate keeps 85% of the previous year's value. */
export const SOL_DISINFLATION_SLOW = 0.15;

/** The cut approved in August 2026 (SIMD-0550): each year the rate keeps 70% of the previous year's value. */
export const SOL_DISINFLATION_FAST = 0.30;

export type InflationSchedule = {
  readonly label: string;
  readonly initial: number;
  readonly terminal: number;
  readonly disinflation: number;
};

export const SOL_SCHEDULE_SLOW: InflationSchedule = {
  label: "Original schedule",
  initial: SOL_INITIAL_INFLATION,
  terminal: SOL_TERMINAL_INFLATION,
  disinflation: SOL_DISINFLATION_SLOW,
};

export const SOL_SCHEDULE_FAST: InflationSchedule = {
  label: "Faster disinflation",
  initial: SOL_INITIAL_INFLATION,
  terminal: SOL_TERMINAL_INFLATION,
  disinflation: SOL_DISINFLATION_FAST,
};

/** The inflation rate for a whole year of the schedule. Year 0 is the schedule's first year. */
export function inflationRateAtYear(year: number, schedule: InflationSchedule = SOL_SCHEDULE_SLOW): number {
  if (!Number.isFinite(year) || year < 0 || !Number.isInteger(year)) throw new Error("Year must be a whole number from 0 up");
  if (!(schedule.disinflation > 0 && schedule.disinflation < 1)) throw new Error("The yearly cut must be between 0 and 1");
  if (!(schedule.terminal >= 0 && schedule.terminal <= schedule.initial)) throw new Error("The floor must sit at or below the starting rate");
  const falling = schedule.initial * (1 - schedule.disinflation) ** year;
  return Math.max(schedule.terminal, falling);
}

/** The first whole year in which the schedule has reached its floor. */
export function yearsToFloor(schedule: InflationSchedule = SOL_SCHEDULE_SLOW): number {
  for (let year = 0; year < 1000; year++) {
    if (inflationRateAtYear(year, schedule) <= schedule.terminal) return year;
  }
  throw new Error("The schedule never reaches its floor");
}

/** Compounding a balance at the schedule's rate for a whole number of years. */
export function supplyAfterYears(amount: number, years: number, schedule: InflationSchedule = SOL_SCHEDULE_SLOW): number {
  if (!Number.isFinite(amount) || amount < 0) throw new Error("The balance must be a number from 0 up");
  if (!Number.isFinite(years) || years < 0 || !Number.isInteger(years)) throw new Error("Years must be a whole number from 0 up");
  let balance = amount;
  for (let year = 0; year < years; year++) balance *= 1 + inflationRateAtYear(year, schedule);
  return balance;
}

/** The yearly rates a table should show, oldest first. */
export function inflationTable(years: number, schedule: InflationSchedule = SOL_SCHEDULE_SLOW): { year: number; rate: number }[] {
  if (!Number.isFinite(years) || years < 0 || !Number.isInteger(years)) throw new Error("Years must be a whole number from 0 up");
  return Array.from({ length: years }, (_, year) => ({ year, rate: inflationRateAtYear(year, schedule) }));
}

/**
 * What a staked balance would grow to if it earned the schedule's rate every year.
 * A projection, not a promise: the real rate is read from the chain and staking rewards depend on the validator.
 */
export function stakingProjection(sol: number, years: number, schedule: InflationSchedule = SOL_SCHEDULE_SLOW): { final: number; earned: number } {
  const final = supplyAfterYears(sol, years, schedule);
  return { final, earned: final - sol };
}
