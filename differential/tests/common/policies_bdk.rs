use super::{run, taproot, Coin, Draw, Outcome, Policy, EXCLUDED, REQUIRED, STANDARD, UNCONFIRMED};
use bdk_coin_select::{
    Candidate, ChangePolicy, CoinSelector, Drain, DrainWeights, FeeRate, Replace, Target,
    TargetFee, TargetOutputs, TR_DUST_RELAY_MIN_VALUE,
};

const BASE: Policy = Policy {
    rate: 3000,
    ..STANDARD
};

fn rate(sat_kvb: u64) -> FeeRate {
    assert_eq!(sat_kvb % 1000, 0);
    FeeRate::from_sat_per_vb((sat_kvb / 1000) as f32)
}

#[track_caller]
fn check(coins: &[Coin], rules: &[u8], outputs: usize, policy: Policy) {
    let script = taproot();
    let payments = vec![(10_000, 34); outputs];
    let weights = DrainWeights::TR_KEYSPEND;
    let target = Target {
        fee: TargetFee {
            rate: rate(policy.rate),
            replace: policy.replace.map(|(fee, incremental)| Replace {
                fee,
                incremental_relay_feerate: rate(incremental),
            }),
        },
        outputs: TargetOutputs::fund_outputs(
            payments
                .iter()
                .map(|&(value, _)| (weights.output_weight, value)),
        ),
    };
    let candidates: Vec<_> = coins
        .iter()
        .map(|c| {
            assert!(c.script < 253);
            Candidate::new(c.value, 4 * c.script + c.witness, c.witness != 0)
        })
        .collect();
    let mut bdk = CoinSelector::new(&candidates);
    for (i, &rule) in rules.iter().enumerate() {
        if rule & EXCLUDED != 0 || (rule & UNCONFIRMED != 0 && !policy.allow_unconfirmed) {
            bdk.ban(i);
        } else if rule & REQUIRED != 0 {
            bdk.select(i);
        }
    }

    let actual = run(coins, rules, &payments, &script, policy);
    if policy.drain_all {
        bdk.select_all();
        let minimum = Drain {
            weights,
            value: TR_DUST_RELAY_MIN_VALUE,
        };
        let excess = bdk.excess(target, minimum);
        if excess < 0 {
            assert_eq!(actual, Outcome::Insufficient(excess.unsigned_abs()));
            return;
        }
    } else if let Err(err) = bdk.select_until_target_met(target) {
        assert_eq!(actual, Outcome::Insufficient(err.missing));
        return;
    }

    // BDK uses a strict cutoff. At 3000 sat/kvB, 330 sat qualifies.
    let drain = bdk.drain(
        target,
        ChangePolicy::min_value(weights, TR_DUST_RELAY_MIN_VALUE - 1),
    );
    let expected = Draw {
        indices: bdk.selected_indices().iter().copied().collect(),
        total: bdk.selected_value(),
        weight: bdk.weight(target.outputs, drain.weights),
        fee: bdk.fee(target.value(), drain.value).try_into().unwrap(),
        minimum_fee: bdk.implied_fee(target, drain.weights),
        change: drain.is_some().then(|| (drain.value, script.to_vec())),
    };
    assert_eq!(actual, Outcome::Funded(expected), "{policy:?}");
}

#[test]
fn required_inputs_and_bans_apply_before_funding() {
    // Only the required legacy input at index 5 costs more than its value.
    let coins = [
        Coin::new(1, 91_000, 0, 66),
        Coin::new(2, 12_000, 0, 108),
        Coin::new(3, 6_000, 107, 0),
        Coin::new(4, 4_900, 23, 108),
        Coin::new(5, 6_500, 0, 66),
        Coin::new(6, 1, 107, 0),
        Coin::new(7, 15_300, 0, 66),
    ];
    let rules = [EXCLUDED, UNCONFIRMED, 0, 0, REQUIRED, REQUIRED, 0];
    for allow_unconfirmed in [false, true] {
        for drain_all in [false, true] {
            for replace in [None, Some((2100, 2000))] {
                let policy = Policy {
                    allow_unconfirmed,
                    drain_all,
                    replace,
                    ..BASE
                };
                check(&coins, &rules, 1, policy);
                check(&coins, &rules, 4, policy);
            }
        }
    }
    check(
        &coins,
        &[EXCLUDED, REQUIRED | UNCONFIRMED, 0, 0, 0, REQUIRED, 0],
        1,
        Policy {
            allow_unconfirmed: true,
            ..BASE
        },
    );
}

#[test]
fn adding_change_switches_the_binding_fee_floor() {
    // At 111 vB the replacement requires 361 sat. With change, the
    // requested 3 sat/vB wins at 154 vB and requires 462 sat.
    let policy = Policy {
        replace: Some((250, 1000)),
        ..BASE
    };
    for value in [10_360, 10_361, 10_791, 10_792] {
        check(&[Coin::new(0, value, 0, 66)], &[0], 1, policy);
    }
    let drain = Policy {
        drain_all: true,
        ..policy
    };
    for value in [690, 691] {
        check(&[Coin::new(0, value, 0, 66)], &[0], 0, drain);
    }
    check(&[Coin::new(0, 20_000, 0, 66)], &[UNCONFIRMED], 0, drain);
}

#[test]
fn compact_size_growth_counts_toward_the_replacement_fee() {
    let policy = Policy {
        rate: 1000,
        replace: Some((700, 3000)),
        ..BASE
    };
    // Output 253 adds 45 vB, including the larger output count.
    for value in [2_553_876, 2_553_877] {
        check(&[Coin::new(0, value, 0, 66)], &[REQUIRED], 252, policy);
    }
    let coins: Vec<_> = (0..253).map(|id| Coin::new(id, 1000, 0, 66)).collect();
    // With 253 inputs and change, 15,549 vB leaves exactly 330 sat
    // when the evicted fee is 17,121 sat.
    for evicted in [17_121, 17_122] {
        let policy = Policy {
            rate: 2000,
            replace: Some((evicted, 1000)),
            ..BASE
        };
        check(&coins, &[0; 253], 22, policy);
    }
}
