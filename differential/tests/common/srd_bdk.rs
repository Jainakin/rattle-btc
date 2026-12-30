use super::{run, Coin, Outcome};
use bdk_coin_select::{
    Candidate, ChangePolicy, CoinSelector, DrainWeights, FeeRate, Target, TargetFee, TargetOutputs,
    TR_DUST_RELAY_MIN_VALUE,
};

// SplitMix64 with multiply-high range reduction. Each swap moves the
// next draw to the end of the remaining pool.
fn draw_order(n: usize, mut seed: u64) -> Vec<usize> {
    let mut indices: Vec<_> = (0..n).collect();
    for len in (2..=n).rev() {
        seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        let pick = (u128::from(z) * len as u128) >> 64;
        indices.swap(pick as usize, len - 1);
    }
    indices.reverse();
    indices
}

#[track_caller]
fn check(coins: &[Coin], outputs: usize, seed: u64, sat_vb: u64) {
    let payments = vec![(10_000, 34); outputs];
    let mut script = [0x42; 34];
    script[..2].copy_from_slice(&[0x51, 32]);
    let change = DrainWeights::TR_KEYSPEND;
    let target = Target {
        fee: TargetFee::from_feerate(FeeRate::from_sat_per_vb(sat_vb as f32)),
        outputs: TargetOutputs::fund_outputs(
            payments.iter().map(|&(v, _)| (change.output_weight, v)),
        ),
    };
    // BDK selects every candidate in order until funded. All these
    // candidates cover their marginal fee, even in mixed transactions.
    let order = draw_order(coins.len(), seed);
    let candidates: Vec<_> = order
        .iter()
        .map(|&i| {
            let c = coins[i];
            assert!(c.script < 253);
            Candidate::new(c.value, 4 * c.script + c.witness, c.witness != 0)
        })
        .collect();
    let mut bdk = CoinSelector::new(&candidates);
    let result = bdk.select_until_target_met(target);
    let actual = run(coins, &payments, seed, sat_vb * 1000, 3000, &script);
    let draw = match (result, actual) {
        (Err(err), Outcome::Insufficient(missing)) => {
            assert_eq!(missing, err.missing, "seed {seed}");
            return;
        }
        (Ok(()), Outcome::Funded(draw)) => draw,
        pair => panic!("BDK and draw disagree for seed {seed}: {pair:?}"),
    };

    // BDK tests excess > min_value. P2TR dust at 3,000 sat/kvB is inclusive.
    let drain = bdk.drain(
        target,
        ChangePolicy::min_value(change, TR_DUST_RELAY_MIN_VALUE - 1),
    );
    let indices: Vec<_> = bdk.selected_indices().iter().map(|&i| order[i]).collect();
    assert_eq!(draw.indices, indices, "seed {seed}");
    assert_eq!(draw.total, bdk.selected_value());
    assert_eq!(draw.weight, bdk.weight(target.outputs, drain.weights));
    assert_eq!(draw.minimum_fee, bdk.implied_fee(target, drain.weights));
    assert_eq!(
        draw.fee,
        u64::try_from(bdk.fee(target.value(), drain.value)).unwrap()
    );
    assert_eq!(
        draw.change,
        drain.is_some().then(|| (drain.value, script.to_vec()))
    );
}

#[test]
fn exact_funding_shortfall_and_dust() {
    check(&[], 1, 0, 3);
    // One Taproot input costs 111 vB without change, 154 vB with change.
    for value in [10_332, 10_333, 10_791, 10_792, 10_793] {
        check(&[Coin::new(0, value, 0, 66)], 1, 0, 3);
    }
    // Output 253 adds two more CompactSize bytes at 3 sat/vB.
    for value in [2_553_176, 2_553_177] {
        check(&[Coin::new(0, value, 0, 66)], 252, 0, 3);
    }
    // The empty legacy witness makes this 1,037 WU, or 260 vB.
    for value in [3_779, 3_780] {
        check(
            &[Coin::new(1, 7_000, 107, 0), Coin::new(2, value, 0, 66)],
            1,
            1,
            3,
        );
    }
}

#[test]
fn mixed_draws_stop_at_the_first_funded_prefix() {
    let coins = [
        Coin::new(1, 6_000, 0, 66),
        Coin::new(256, 7_500, 107, 0),
        Coin::new(8, 3_900, 0, 108),
        Coin::new(2, 4_900, 23, 108),
        Coin::new(5, 9_000, 0, 66),
        Coin::new(3, 12_345, 107, 0),
    ];
    for seed in (0..32).chain([1 << 63, u64::MAX]) {
        check(&coins, 1 + seed as usize % 4, seed, 1 + (seed / 4) % 4);
    }
}
