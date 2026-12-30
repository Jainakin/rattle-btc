use super::{run, Coin};
use bdk_coin_select::{
    metrics::Changeless, Candidate, ChangePolicy, CoinSelector, Drain, DrainWeights, FeeRate,
    Target, TargetFee, TargetOutputs,
};
use Expected::*;

enum Expected {
    NoSolution,
    SameInputs,
    LessWaste,
}

#[track_caller]
fn check(coins: &[Coin], outputs: usize, now: u64, later: u64, expected: Expected) {
    let budget = 1 << (coins.len() + 1);
    let change = DrainWeights::TR_KEYSPEND;
    let payments = vec![(10_000, 34); outputs];
    let search = run(
        coins,
        &payments,
        now * 1000,
        later * 1000,
        (34, 0, 66),
        budget,
    );
    assert!(search.complete && search.visited <= budget);

    // Small whole sat/vB rates and products below 2^24 are exact in BDK.
    let rate = FeeRate::from_sat_per_vb(now as f32);
    let future = FeeRate::from_sat_per_vb(later as f32);
    let target = Target {
        fee: TargetFee::from_feerate(rate),
        outputs: TargetOutputs::fund_outputs(
            payments.iter().map(|&(v, _)| (change.output_weight, v)),
        ),
    };
    // BDK tests the remaining value after paying for the extra output.
    // Only the future spend fee remains to reach the inclusive cost limit.
    let change_policy = ChangePolicy::min_value(change, change.spend_fee(future));
    let candidates: Vec<_> = coins
        .iter()
        .map(|c| {
            assert!(c.script < 253);
            Candidate::new(c.value, 4 * c.script + c.witness, c.witness != 0)
        })
        .collect();
    let mut bdk = CoinSelector::new(&candidates);
    let result = bdk.run_bnb(
        Changeless {
            target,
            change_policy,
        },
        budget as usize,
    );
    if matches!(expected, NoSolution) {
        assert!(result.unwrap_err().rounds < budget as usize);
        assert!(search.selection.is_none());
        return;
    }
    result.unwrap();
    let selection = search.selection.unwrap();
    let mut chosen = CoinSelector::new(&candidates);
    for i in selection.indices {
        assert!(chosen.select(i));
    }
    for s in [&bdk, &chosen] {
        assert!(s.is_target_met(target));
        assert_eq!(s.drain(target, change_policy), Drain::NONE);
    }
    assert_eq!(selection.total, chosen.selected_value());
    assert_eq!(
        selection.weight,
        chosen.weight(target.outputs, DrainWeights::NONE)
    );
    assert_eq!(
        selection.fee,
        u64::try_from(chosen.fee(target.value(), 0)).unwrap()
    );
    assert_eq!(
        selection.minimum_fee,
        chosen.implied_fee(target, DrainWeights::NONE)
    );
    assert_eq!(
        selection.cost_of_change,
        change.waste(rate, future, outputs).ceil() as u64
    );

    // Changeless scores all valid solutions equally. Compare its first
    // solution to the completed search under BDK's undiscounted waste.
    if matches!(expected, SameInputs) {
        assert_eq!(chosen.selected_indices(), bdk.selected_indices());
    } else {
        assert!(
            chosen.waste(target, future, Drain::NONE, 1.0)
                < bdk.waste(target, future, Drain::NONE, 1.0)
        );
    }
}

#[test]
fn changeless_boundaries() {
    for (outputs, value, outcome) in [
        (1, 10_332, NoSolution),
        (1, 10_333, SameInputs),
        (1, 10_520, SameInputs),
        (1, 10_521, NoSolution),
        // The 253rd output costs two extra bytes for CompactSize.
        (252, 2_552_905, SameInputs),
        (252, 2_552_906, NoSolution),
    ] {
        check(&[Coin::new(0, value, 0, 66)], outputs, 3, 1, outcome);
    }
    check(&[Coin::new(0, 10_000, 0, 66)], 1, 0, 0, SameInputs);
    check(&[Coin::new(0, 10_001, 0, 66)], 1, 0, 0, NoSolution);
}

#[test]
fn mixed_selection_counts_the_empty_legacy_witness() {
    // 1,037 WU rounds up to 260 vB. Missing the empty stack saves a vbyte.
    for (value, outcome) in [(3_779, NoSolution), (3_780, SameInputs)] {
        let coins = [
            Coin::new(1, 7_000, 107, 0),
            Coin::new(2, 19_000, 0, 108),
            Coin::new(3, value, 0, 66),
        ];
        check(&coins, 1, 3, 1, outcome);
    }
}

#[test]
fn long_term_rate_changes_the_preferred_input() {
    // Taproot overpays by 100 sat. The heavier legacy input pays exactly.
    let coins = [Coin::new(1, 10_433, 0, 66), Coin::new(2, 10_603, 107, 0)];
    check(&coins, 1, 3, 1, SameInputs);
    check(&coins, 1, 3, 4, LessWaste);
}

#[test]
fn exact_mixed_pair_beats_two_taproot_inputs_at_equal_rates() {
    let coins = [
        Coin::new(1, 6_100, 0, 66),
        Coin::new(2, 7_000, 107, 0),
        Coin::new(3, 4_500, 0, 66),
        Coin::new(4, 3_780, 0, 66),
    ];
    check(&coins, 1, 3, 3, LessWaste);
}
