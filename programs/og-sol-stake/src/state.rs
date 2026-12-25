//! The staking rules as a state machine with no accounts and no token calls.
//! The processor in `lib.rs` only checks accounts, calls these methods and moves the amounts they return.
//!
//! Rules:
//! - Everything staked is constant inside an epoch: a new stake starts earning at the next epoch,
//!   and an unstaked amount keeps earning until the epoch it was unstaked in ends, then can be withdrawn.
//! - An epoch with stake issues `epoch_issuance(supply, epoch)` and all of it belongs to that epoch's stakers,
//!   in proportion to stake. An epoch with no stake issues nothing.
//! - Rewards are only ever minted when a staker claims them, so the coins minted can never exceed the coins issued.
//! - Every division rounds down: stakers together can be owed less than was issued, never more.

use crate::math::{epoch_issuance, mul_div, ACC_SCALE, EPOCH_SECONDS, GENESIS_UNITS};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleError {
    /// The pool is behind the clock: call Settle until it has caught up.
    SettleFirst,
    ZeroAmount,
    NotEnoughActive,
    NothingToWithdraw,
    NothingToClaim,
    Overflow,
    /// A check that must always hold did not. Nothing is moved.
    Invariant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pool {
    /// When epoch 0 began (unix seconds).
    pub start_ts: i64,
    /// Every epoch before this one has been settled.
    pub epoch: u64,
    /// Genesis plus everything issued so far. Burns by holders do not lower it.
    pub supply: u64,
    /// Stake earning in the current epoch.
    pub total_active: u64,
    /// Stake that starts earning at the next epoch.
    pub activating: u64,
    /// Stake that stops earning at the next epoch.
    pub deactivating: u64,
    /// Rewards per staked raw unit since the start, times ACC_SCALE.
    pub acc: u128,
    /// Everything issued to stakers so far.
    pub issued: u64,
    /// Everything actually minted to stakers so far. Always at most `issued`.
    pub minted: u64,
    /// Staked coins the vault holds for stakers.
    pub principal: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Stake {
    pub active: u64,
    /// `acc` when `active` was last paid up.
    pub snap: u128,
    pub pending: u64,
    pub pending_epoch: u64,
    /// The `acc` from which `pending` starts earning: the value after its deposit epoch settles.
    pub pending_acc: u128,
    pub cooling: u64,
    pub cooling_epoch: u64,
    /// What `cooling` earns for the epoch it was unstaked in; released together with it.
    pub cooling_reward: u64,
    pub withdrawable: u64,
    pub owed: u64,
}

pub fn epoch_at(start_ts: i64, now: i64) -> u64 {
    if now <= start_ts {
        0
    } else {
        ((now - start_ts) / EPOCH_SECONDS) as u64
    }
}

impl Pool {
    pub fn new(start_ts: i64) -> Self {
        Pool { start_ts, epoch: 0, supply: GENESIS_UNITS, total_active: 0, activating: 0, deactivating: 0, acc: 0, issued: 0, minted: 0, principal: 0 }
    }

    /// The current epoch's issuance (0 when nothing is staked).
    pub fn epoch_issue(&self) -> u64 {
        if self.total_active == 0 {
            0
        } else {
            epoch_issuance(self.supply, self.epoch)
        }
    }

    /// What one staked raw unit earns for the current epoch, times ACC_SCALE.
    pub fn epoch_delta(&self) -> u128 {
        if self.total_active == 0 {
            0
        } else {
            self.epoch_issue() as u128 * ACC_SCALE / self.total_active as u128
        }
    }

    /// Settles up to `max_steps` finished epochs. Returns true when the pool has caught up with `now`.
    pub fn settle(&mut self, now: i64, max_steps: u64) -> Result<bool, RuleError> {
        let target = epoch_at(self.start_ts, now);
        let mut steps = 0;
        while self.epoch < target {
            if self.total_active == 0 && self.activating == 0 {
                // nothing staked and nothing arriving: these epochs issue nothing
                if self.deactivating != 0 {
                    return Err(RuleError::Invariant);
                }
                self.epoch = target;
                break;
            }
            if steps == max_steps {
                return Ok(false);
            }
            let issue = self.epoch_issue();
            self.acc = self.acc.checked_add(self.epoch_delta()).ok_or(RuleError::Overflow)?;
            self.supply = self.supply.checked_add(issue).ok_or(RuleError::Overflow)?;
            self.issued = self.issued.checked_add(issue).ok_or(RuleError::Overflow)?;
            self.total_active = self
                .total_active
                .checked_add(self.activating)
                .and_then(|v| v.checked_sub(self.deactivating))
                .ok_or(RuleError::Invariant)?;
            self.activating = 0;
            self.deactivating = 0;
            self.epoch += 1;
            steps += 1;
        }
        Ok(true)
    }

    fn require_current(&self, now: i64) -> Result<(), RuleError> {
        if self.epoch == epoch_at(self.start_ts, now) {
            Ok(())
        } else {
            Err(RuleError::SettleFirst)
        }
    }

    /// Brings one staker up to date with a pool that has caught up with the clock.
    fn sync(&self, stake: &mut Stake) -> Result<(), RuleError> {
        let earned = mul_div(stake.active, self.acc.checked_sub(stake.snap).ok_or(RuleError::Invariant)?, ACC_SCALE).ok_or(RuleError::Overflow)?;
        stake.owed = stake.owed.checked_add(earned).ok_or(RuleError::Overflow)?;
        stake.snap = self.acc;
        if stake.pending > 0 && stake.pending_epoch < self.epoch {
            let earned = mul_div(stake.pending, self.acc.checked_sub(stake.pending_acc).ok_or(RuleError::Invariant)?, ACC_SCALE).ok_or(RuleError::Overflow)?;
            stake.owed = stake.owed.checked_add(earned).ok_or(RuleError::Overflow)?;
            stake.active = stake.active.checked_add(stake.pending).ok_or(RuleError::Overflow)?;
            stake.pending = 0;
        }
        if stake.cooling > 0 && stake.cooling_epoch < self.epoch {
            stake.owed = stake.owed.checked_add(stake.cooling_reward).ok_or(RuleError::Overflow)?;
            stake.withdrawable = stake.withdrawable.checked_add(stake.cooling).ok_or(RuleError::Overflow)?;
            stake.cooling = 0;
            stake.cooling_reward = 0;
        }
        Ok(())
    }

    /// Takes `amount` into the vault. It starts earning at the next epoch.
    pub fn stake(&mut self, stake: &mut Stake, amount: u64, now: i64) -> Result<(), RuleError> {
        self.require_current(now)?;
        if amount == 0 {
            return Err(RuleError::ZeroAmount);
        }
        self.sync(stake)?;
        stake.pending = stake.pending.checked_add(amount).ok_or(RuleError::Overflow)?;
        stake.pending_epoch = self.epoch;
        stake.pending_acc = self.acc.checked_add(self.epoch_delta()).ok_or(RuleError::Overflow)?;
        self.activating = self.activating.checked_add(amount).ok_or(RuleError::Overflow)?;
        self.principal = self.principal.checked_add(amount).ok_or(RuleError::Overflow)?;
        Ok(())
    }

    /// Stops `amount` of earning stake. It earns this epoch's reward and can be withdrawn from the next epoch.
    pub fn unstake(&mut self, stake: &mut Stake, amount: u64, now: i64) -> Result<(), RuleError> {
        self.require_current(now)?;
        if amount == 0 {
            return Err(RuleError::ZeroAmount);
        }
        self.sync(stake)?;
        if amount > stake.active {
            return Err(RuleError::NotEnoughActive);
        }
        let reward = mul_div(amount, self.epoch_delta(), ACC_SCALE).ok_or(RuleError::Overflow)?;
        stake.active -= amount;
        stake.cooling = stake.cooling.checked_add(amount).ok_or(RuleError::Overflow)?;
        stake.cooling_epoch = self.epoch;
        stake.cooling_reward = stake.cooling_reward.checked_add(reward).ok_or(RuleError::Overflow)?;
        self.deactivating = self.deactivating.checked_add(amount).ok_or(RuleError::Overflow)?;
        if self.deactivating > self.total_active {
            return Err(RuleError::Invariant);
        }
        Ok(())
    }

    /// Returns the staked coins to send back from the vault.
    pub fn withdraw(&mut self, stake: &mut Stake, now: i64) -> Result<u64, RuleError> {
        self.require_current(now)?;
        self.sync(stake)?;
        let amount = stake.withdrawable;
        if amount == 0 {
            return Err(RuleError::NothingToWithdraw);
        }
        self.principal = self.principal.checked_sub(amount).ok_or(RuleError::Invariant)?;
        stake.withdrawable = 0;
        Ok(amount)
    }

    /// Returns the new coins to mint to the staker.
    pub fn claim(&mut self, stake: &mut Stake, now: i64) -> Result<u64, RuleError> {
        self.require_current(now)?;
        self.sync(stake)?;
        let amount = stake.owed;
        if amount == 0 {
            return Err(RuleError::NothingToClaim);
        }
        let minted = self.minted.checked_add(amount).ok_or(RuleError::Overflow)?;
        if minted > self.issued {
            return Err(RuleError::Invariant);
        }
        self.minted = minted;
        stake.owed = 0;
        Ok(amount)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::EPOCHS_PER_YEAR;

    const E: i64 = EPOCH_SECONDS;
    const COIN: u64 = 1_000_000_000;

    fn caught_up(pool: &mut Pool, now: i64) {
        while !pool.settle(now, 64).unwrap() {}
    }

    #[test]
    fn a_new_stake_earns_nothing_in_its_first_epoch() {
        let mut pool = Pool::new(1000);
        let mut a = Stake::default();
        pool.stake(&mut a, 100 * COIN, 1000 + 10).unwrap();
        caught_up(&mut pool, 1000 + E);
        assert_eq!(pool.issued, 0);
        assert_eq!(pool.supply, GENESIS_UNITS);
        assert_eq!(pool.total_active, 100 * COIN);
        assert_eq!(pool.claim(&mut a, 1000 + E), Err(RuleError::NothingToClaim));
    }

    #[test]
    fn a_lone_staker_gets_the_whole_epoch() {
        let mut pool = Pool::new(0);
        let mut a = Stake::default();
        pool.stake(&mut a, 100 * COIN, 5).unwrap();
        caught_up(&mut pool, 2 * E);
        let issue = epoch_issuance(GENESIS_UNITS, 1);
        assert_eq!(pool.issued, issue);
        let got = pool.claim(&mut a, 2 * E).unwrap();
        assert!(got <= issue && issue - got < 100 * COIN / 1_000_000 + 2, "{got} vs {issue}");
        assert_eq!(pool.minted, got);
    }

    #[test]
    fn two_stakers_split_by_stake() {
        let mut pool = Pool::new(0);
        let (mut a, mut b) = (Stake::default(), Stake::default());
        pool.stake(&mut a, 300 * COIN, 1).unwrap();
        pool.stake(&mut b, 100 * COIN, 2).unwrap();
        caught_up(&mut pool, 2 * E);
        let issue = pool.issued;
        let ga = pool.claim(&mut a, 2 * E).unwrap();
        let gb = pool.claim(&mut b, 2 * E).unwrap();
        assert!(ga + gb <= issue);
        assert!(issue - ga - gb < 1_000);
        assert!((ga as i128 - 3 * gb as i128).abs() < 4);
    }

    #[test]
    fn unstaked_coins_earn_their_last_epoch_and_wait_one_epoch() {
        let mut pool = Pool::new(0);
        let mut a = Stake::default();
        pool.stake(&mut a, 100 * COIN, 1).unwrap();
        caught_up(&mut pool, E + 1);
        pool.unstake(&mut a, 100 * COIN, E + 1).unwrap();
        assert_eq!(pool.withdraw(&mut a, E + 2), Err(RuleError::NothingToWithdraw));
        assert_eq!(pool.unstake(&mut a, 1, E + 2), Err(RuleError::NotEnoughActive));
        caught_up(&mut pool, 2 * E);
        assert_eq!(pool.total_active, 0);
        assert_eq!(pool.withdraw(&mut a, 2 * E), Ok(100 * COIN));
        assert_eq!(pool.withdraw(&mut a, 2 * E), Err(RuleError::NothingToWithdraw));
        let got = pool.claim(&mut a, 2 * E).unwrap();
        assert!(got <= pool.issued && pool.issued - got < 1_000);
        assert_eq!(pool.principal, 0);
        // nothing staked afterwards: time passes and nothing is issued
        let issued = pool.issued;
        caught_up(&mut pool, 500 * E);
        assert_eq!(pool.issued, issued);
        assert_eq!(pool.epoch, 500);
    }

    #[test]
    fn user_actions_are_refused_while_the_pool_is_behind() {
        let mut pool = Pool::new(0);
        let mut a = Stake::default();
        pool.stake(&mut a, COIN, 1).unwrap();
        assert_eq!(pool.stake(&mut a, COIN, 3 * E), Err(RuleError::SettleFirst));
        assert_eq!(pool.claim(&mut a, 3 * E), Err(RuleError::SettleFirst));
        assert_eq!(pool.settle(200 * E, 64), Ok(false));
        assert_eq!(pool.epoch, 64);
        caught_up(&mut pool, 200 * E);
        assert_eq!(pool.epoch, 200);
    }

    #[test]
    fn the_supply_follows_the_schedule_when_stake_never_leaves() {
        let mut pool = Pool::new(0);
        let mut a = Stake::default();
        pool.stake(&mut a, COIN, 0).unwrap();
        let mut supply = GENESIS_UNITS;
        let years = 13;
        for epoch in 1..years * EPOCHS_PER_YEAR {
            supply += epoch_issuance(supply, epoch);
        }
        caught_up(&mut pool, (years * EPOCHS_PER_YEAR) as i64 * E);
        assert_eq!(pool.supply, supply);
        assert_eq!(pool.issued, supply - GENESIS_UNITS);
        let got = pool.claim(&mut a, (years * EPOCHS_PER_YEAR) as i64 * E).unwrap();
        assert!(got <= pool.issued);
    }

    /// Random staking, unstaking, withdrawing and claiming by many stakers over many epochs.
    #[test]
    fn random_runs_never_mint_more_than_issued_and_never_lose_staked_coins() {
        for run in 0..40u64 {
            let mut seed = 0xD1B5_4A32_D192_ED03u64 ^ run.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut next = move || {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                seed
            };
            let mut pool = Pool::new(0);
            let mut stakes = [Stake::default(); 6];
            let mut wallets = [0u64; 6]; // what each staker has put in, minus what came back
            let mut paid_in = 0u128;
            let mut paid_out = 0u128;
            let mut claimed = 0u128;
            let mut now = 0i64;
            for _ in 0..3000 {
                now += (next() % (E as u64 * 3 / 2)) as i64;
                caught_up(&mut pool, now);
                let who = (next() % 6) as usize;
                let stake = &mut stakes[who];
                match next() % 5 {
                    0 | 1 => {
                        let amount = 1 + next() % (1 << (next() % 50));
                        if pool.stake(stake, amount, now).is_ok() {
                            wallets[who] += amount;
                            paid_in += amount as u128;
                        }
                    }
                    2 => {
                        if stake.active > 0 {
                            let amount = 1 + next() % stake.active;
                            pool.unstake(stake, amount, now).unwrap();
                        }
                    }
                    3 => {
                        if let Ok(amount) = pool.withdraw(stake, now) {
                            assert!(amount <= wallets[who]);
                            wallets[who] -= amount;
                            paid_out += amount as u128;
                        }
                    }
                    _ => {
                        if let Ok(amount) = pool.claim(stake, now) {
                            claimed += amount as u128;
                        }
                    }
                }
                assert_eq!(pool.principal as u128, paid_in - paid_out);
                assert_eq!(pool.minted as u128, claimed);
                assert!(pool.minted <= pool.issued);
                assert_eq!(pool.supply, GENESIS_UNITS + pool.issued);
                let held: u128 = stakes.iter().map(|s| s.active as u128 + s.pending as u128 + s.cooling as u128 + s.withdrawable as u128).sum();
                assert_eq!(held, pool.principal as u128);
            }
            // everyone leaves: every staked coin comes back and no more than was issued is minted
            for round in 0..3 {
                now += E;
                caught_up(&mut pool, now);
                for (who, stake) in stakes.iter_mut().enumerate() {
                    if round == 0 {
                        let _ = pool.claim(stake, now);
                        if stake.active > 0 {
                            pool.unstake(stake, stake.active, now).unwrap();
                        }
                    }
                    if let Ok(amount) = pool.withdraw(stake, now) {
                        wallets[who] -= amount;
                    }
                    let _ = pool.claim(stake, now);
                }
            }
            assert_eq!(wallets, [0u64; 6]);
            assert_eq!(pool.principal, 0);
            assert_eq!(pool.total_active, 0);
            assert!(pool.minted <= pool.issued);
            assert!(stakes.iter().all(|s| s.owed == 0 && s.cooling_reward == 0));
        }
    }
}
