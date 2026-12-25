//! The issuance schedule as integer arithmetic. No accounts, no clock: everything here is checkable off chain.
//! `src/lib/og-stake.ts` in the site repeats these functions and both are checked against the same vectors.

/// Raw units per whole coin.
pub const DECIMALS: u8 = 9;
/// Every coin starts with exactly 500,000,000 whole coins.
pub const GENESIS_UNITS: u64 = 500_000_000 * 1_000_000_000;
/// An epoch is two days.
pub const EPOCH_SECONDS: i64 = 172_800;
/// A schedule year is 182 epochs.
pub const EPOCHS_PER_YEAR: u64 = 182;
/// Rates are parts per 10^12.
pub const RATE_SCALE: u128 = 1_000_000_000_000;
/// 8% a year in the first schedule year.
pub const INITIAL_RATE: u128 = 80_000_000_000;
/// Never below 1.5% a year.
pub const FLOOR_RATE: u128 = 15_000_000_000;
/// Each year keeps 85% of the previous year's rate.
pub const KEEP_NUMERATOR: u128 = 85;
pub const KEEP_DENOMINATOR: u128 = 100;
/// Reward-per-staked-unit is kept times 10^12.
pub const ACC_SCALE: u128 = 1_000_000_000_000;

/// The yearly rate for a schedule year, rounded down at each yearly step.
pub fn year_rate(year: u64) -> u128 {
    let mut rate = INITIAL_RATE;
    let mut done = 0u64;
    while done < year && rate > FLOOR_RATE {
        rate = rate * KEEP_NUMERATOR / KEEP_DENOMINATOR;
        done += 1;
    }
    rate.max(FLOOR_RATE)
}

/// New raw units issued in one epoch for a given supply, rounded down, and never past what a u64 can hold.
pub fn epoch_issuance(supply: u64, epoch: u64) -> u64 {
    let issued = supply as u128 * year_rate(epoch / EPOCHS_PER_YEAR) / (RATE_SCALE * EPOCHS_PER_YEAR as u128);
    let room = (u64::MAX - supply) as u128;
    issued.min(room) as u64
}

/// floor(a * b / d) without overflowing on the way. `None` when d is 0, d does not fit in 64 bits, or the answer does not.
pub fn mul_div(a: u64, b: u128, d: u128) -> Option<u64> {
    if d == 0 || d > u64::MAX as u128 {
        return None;
    }
    let a = a as u128;
    let high = a * (b >> 64);
    let low = a * (b & u64::MAX as u128);
    let (q1, r1) = (high / d, high % d);
    if q1 != 0 {
        return None;
    }
    let shifted = r1 << 64;
    let total = (low / d).checked_add(shifted / d)?.checked_add((low % d + shifted % d) / d)?;
    u64::try_from(total).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_starts_at_eight_percent_and_stops_at_the_floor() {
        assert_eq!(year_rate(0), 80_000_000_000);
        assert_eq!(year_rate(1), 68_000_000_000);
        assert_eq!(year_rate(2), 57_800_000_000);
        assert!(year_rate(10) > FLOOR_RATE);
        assert_eq!(year_rate(11), FLOOR_RATE);
        assert_eq!(year_rate(5_000_000), FLOOR_RATE);
        for year in 0..40 {
            assert!(year_rate(year + 1) <= year_rate(year));
        }
    }

    #[test]
    fn first_epoch_issues_eight_percent_over_182() {
        // 500M * 8% / 182 = 219,780.219780219 coins
        assert_eq!(epoch_issuance(GENESIS_UNITS, 0), 219_780_219_780_219);
        assert_eq!(epoch_issuance(GENESIS_UNITS, 181), 219_780_219_780_219);
        assert_eq!(epoch_issuance(GENESIS_UNITS, 182), 186_813_186_813_186);
        assert_eq!(epoch_issuance(0, 0), 0);
    }

    #[test]
    fn issuance_never_overflows_the_supply() {
        assert_eq!(epoch_issuance(u64::MAX, 0), 0);
        let near = u64::MAX - 5;
        assert_eq!(epoch_issuance(near, 0), 5);
    }

    #[test]
    fn mul_div_matches_wide_arithmetic() {
        assert_eq!(mul_div(10, 3, 4), Some(7));
        assert_eq!(mul_div(u64::MAX, ACC_SCALE, ACC_SCALE), Some(u64::MAX));
        assert_eq!(mul_div(u64::MAX, u128::MAX, 1), None);
        assert_eq!(mul_div(1, 1, 0), None);
        assert_eq!(mul_div(0, u128::MAX, 7), Some(0));
        // a case where a * b does not fit in 128 bits but the answer does
        assert_eq!(mul_div(1 << 63, (1u128 << 100) + 3, 1 << 63), None);
        assert_eq!(mul_div(1 << 40, (1u128 << 80) + 5, 1u128 << 60), Some(1 << 60));
    }

    #[test]
    fn mul_div_agrees_with_plain_math_when_plain_math_fits() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..20_000 {
            let a = next() >> (next() % 64);
            let b = (next() >> (next() % 64)) as u128;
            let d = ((next() >> (next() % 63)) as u128).max(1);
            let exact = a as u128 * b / d;
            assert_eq!(mul_div(a, b, d), u64::try_from(exact).ok());
        }
    }
}
