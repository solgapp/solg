//! Replays the vectors the site's TypeScript rules produced (src/test/fixtures/og-stake-vectors.json).
//! The site and the program must agree on every number.
use og_sol_stake::{
    math::{epoch_issuance, year_rate},
    state::{Pool, Stake},
};
use serde_json::Value;

fn n<T: std::str::FromStr>(value: &Value) -> T
where
    T::Err: std::fmt::Debug,
{
    value.as_str().expect("a number written as text").parse().unwrap()
}

#[test]
fn the_program_and_the_site_agree() {
    let file: Value = serde_json::from_str(include_str!("../../../src/test/fixtures/og-stake-vectors.json")).unwrap();

    for (year, rate) in file["rates"].as_array().unwrap().iter().enumerate() {
        assert_eq!(year_rate(year as u64), n::<u128>(rate), "rate of year {year}");
    }
    let issuance = file["issuance"].as_array().unwrap();
    assert!(issuance.len() > 40);
    for v in issuance {
        assert_eq!(epoch_issuance(n(&v["supply"]), n(&v["epoch"])), n::<u64>(&v["issued"]), "{v}");
    }

    let scenario = &file["scenario"];
    let mut pool = Pool::new(n(&scenario["startTs"]));
    let mut stakes = [Stake::default(); 5];
    let steps = scenario["steps"].as_array().unwrap();
    assert!(steps.len() >= 1000);
    for (index, step) in steps.iter().enumerate() {
        let now: i64 = n(&step["now"]);
        while !pool.settle(now, 64).unwrap() {}
        let stake = &mut stakes[step["who"].as_u64().unwrap() as usize];
        let amount: u64 = n(&step["amount"]);
        let result = match step["op"].as_str().unwrap() {
            "stake" => pool.stake(stake, amount, now).map(|_| "ok".to_string()),
            "unstake" => pool.unstake(stake, amount, now).map(|_| "ok".to_string()),
            "withdraw" => pool.withdraw(stake, now).map(|v| v.to_string()),
            "claim" => pool.claim(stake, now).map(|v| v.to_string()),
            other => panic!("unknown step {other}"),
        }
        .unwrap_or_else(|e| format!("{e:?}"));
        assert_eq!(result, step["result"].as_str().unwrap(), "step {index}: {step}");
    }

    let p = &scenario["pool"];
    assert_eq!(pool.epoch, n::<u64>(&p["epoch"]));
    assert_eq!(pool.supply, n::<u64>(&p["supply"]));
    assert_eq!(pool.total_active, n::<u64>(&p["totalActive"]));
    assert_eq!(pool.activating, n::<u64>(&p["activating"]));
    assert_eq!(pool.deactivating, n::<u64>(&p["deactivating"]));
    assert_eq!(pool.acc, n::<u128>(&p["acc"]));
    assert_eq!(pool.issued, n::<u64>(&p["issued"]));
    assert_eq!(pool.minted, n::<u64>(&p["minted"]));
    assert_eq!(pool.principal, n::<u64>(&p["principal"]));
    assert!(pool.minted > 0 && pool.minted <= pool.issued);
    for (stake, s) in stakes.iter().zip(scenario["stakes"].as_array().unwrap()) {
        assert_eq!(stake.active, n::<u64>(&s["active"]));
        assert_eq!(stake.snap, n::<u128>(&s["snap"]));
        assert_eq!(stake.pending, n::<u64>(&s["pending"]));
        assert_eq!(stake.pending_acc, n::<u128>(&s["pendingAcc"]));
        assert_eq!(stake.cooling, n::<u64>(&s["cooling"]));
        assert_eq!(stake.cooling_reward, n::<u64>(&s["coolingReward"]));
        assert_eq!(stake.withdrawable, n::<u64>(&s["withdrawable"]));
        assert_eq!(stake.owed, n::<u64>(&s["owed"]));
    }
}
