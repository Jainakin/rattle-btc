#[path = "common/srd_bdk.rs"]
mod bdk;
#[path = "common/coins.rs"]
mod coins;
mod common;

use coins::{append_request, Coin, BINARY, MONEY};
use common::{accepted, compare};
use std::collections::BTreeSet;

#[derive(Debug, PartialEq)]
struct Draw {
    indices: Vec<usize>,
    total: u64,
    weight: u64,
    fee: u64,
    minimum_fee: u64,
    change: Option<(u64, Vec<u8>)>,
}

#[derive(Debug, PartialEq)]
enum Outcome {
    Funded(Draw),
    Insufficient(u64),
    WeightLimit,
}

fn request(
    coins: &[Coin],
    payments: &[(u64, u64)],
    seed: u64,
    rate: u64,
    relay: u64,
    change: &[u8],
) -> Vec<u8> {
    let mut bytes: Vec<_> = [seed, rate, relay, change.len() as u64]
        .into_iter()
        .flat_map(u64::to_be_bytes)
        .collect();
    bytes.extend(change);
    append_request(&mut bytes, coins, payments);
    bytes
}

fn word(data: &mut &[u8]) -> u64 {
    let (head, tail) = data.split_first_chunk().unwrap();
    *data = tail;
    u64::from_be_bytes(*head)
}

#[track_caller]
fn run(
    coins: &[Coin],
    payments: &[(u64, u64)],
    seed: u64,
    rate: u64,
    relay: u64,
    change: &[u8],
) -> Outcome {
    let bytes = accepted(
        BINARY,
        b'D',
        &request(coins, payments, seed, rate, relay, change),
    );
    let mut data = bytes.as_slice();
    match word(&mut data) {
        1 => return Outcome::Insufficient(u64::from_be_bytes(data.try_into().unwrap())),
        2 if data.is_empty() => return Outcome::WeightLimit,
        0 => (),
        status => panic!("invalid result {status}"),
    }
    let total = word(&mut data);
    let weight = word(&mut data);
    let fee = word(&mut data);
    let minimum_fee = word(&mut data);
    let value = word(&mut data);
    let len = usize::try_from(word(&mut data)).unwrap();
    let (script, mut rest) = data.split_at(len);
    if value > 0 {
        assert_eq!(script, change);
    } else {
        assert!(script.is_empty());
    }
    let mut indices = Vec::new();
    let mut seen = BTreeSet::new();
    while !rest.is_empty() {
        let i = usize::try_from(word(&mut rest)).unwrap();
        assert!(seen.insert(coins[i].id));
        indices.push(i);
    }
    assert!(!indices.is_empty());
    assert_eq!(total, indices.iter().map(|&i| coins[i].value).sum::<u64>());
    assert_eq!(
        total,
        payments.iter().map(|p| p.0).sum::<u64>() + value + fee
    );
    assert!(weight <= 4_000_000 && fee >= minimum_fee);
    assert_eq!(
        u128::from(minimum_fee),
        (u128::from(weight.div_ceil(4)) * u128::from(rate)).div_ceil(1000)
    );
    Outcome::Funded(Draw {
        indices,
        total,
        weight,
        fee,
        minimum_fee,
        change: (value > 0).then(|| (value, script.to_vec())),
    })
}

fn witness_script() -> [u8; 22] {
    let mut script = [7; 22];
    script[0] = 0;
    script[1] = 20;
    script
}

#[test]
fn splitmix64_orders_and_replay() {
    // Vigna's SplitMix64, high half of the scaled word, swap with the last slot.
    let coins: Vec<_> = (0..8).map(|id| Coin::new(id, 1000, 0, 66)).collect();
    for (seed, indices) in [
        (0, [7, 3, 0, 4, 5, 6, 2, 1]),
        (1, [4, 5, 6, 2, 1, 7, 3, 0]),
        (42, [5, 1, 6, 7, 0, 2, 3, 4]),
        (u64::MAX, [7, 6, 1, 2, 4, 3, 5, 0]),
    ] {
        let choose = || run(&coins, &[(8000, 34)], seed, 0, 3000, &witness_script());
        let first = choose();
        assert_eq!(first, choose());
        let Outcome::Funded(draw) = first else {
            panic!("expected all eight")
        };
        assert_eq!(draw.indices, indices);
        assert_eq!((draw.weight, draw.fee, draw.change), (2054, 0, None));
    }
}

#[test]
fn dust_and_fee_rounding_use_the_final_output_set() {
    let script = witness_script();
    let pick = |value, relay| {
        run(
            &[Coin::new(0, value, 0, 66)],
            &[(10000, 34)],
            0,
            2001,
            relay,
            &script,
        )
    };
    // 111 vB costs 223 sat, 142 vB costs 285 sat. Dust is 3 * (31 + 67).
    assert_eq!(pick(10222, 3000), Outcome::Insufficient(1));
    for (value, relay, change) in [
        (10223, 3000, 0),
        (10285, 0, 0),
        (10286, 0, 1),
        (10578, 3000, 0),
        (10579, 3000, 294),
        (10580, 3000, 295),
        (10580, 4000, 0),
    ] {
        let (weight, fee, minimum_fee) = if change == 0 {
            (444, value - 10000, 223)
        } else {
            (568, 285, 285)
        };
        assert_eq!(
            pick(value, relay),
            Outcome::Funded(Draw {
                indices: vec![0],
                total: value,
                weight,
                fee,
                minimum_fee,
                change: (change > 0).then(|| (change, script.to_vec()))
            })
        );
    }
}

#[test]
fn skip_uneconomic_inputs_and_report_the_exact_shortfall() {
    let pick = |coins: &[Coin]| run(coins, &[(10000, 34)], 0, 2000, 3000, &witness_script());
    assert_eq!(pick(&[]), Outcome::Insufficient(10106));
    for value in [1, 296] {
        // Seed 0 draws the 148 vB legacy candidate first.
        let small = Coin::new(1, value, 107, 0);
        assert_eq!(
            pick(&[Coin::new(0, 10220, 0, 66), small]),
            Outcome::Insufficient(2)
        );
        let Outcome::Funded(d) = pick(&[Coin::new(0, 10222, 0, 66), small]) else {
            panic!()
        };
        assert_eq!(d.indices, [0]);
    }
    assert_eq!(
        run(&[], &[(MONEY, 34)], 1, 2000, 3000, &witness_script()),
        Outcome::Insufficient(MONEY + 106)
    );
}

#[test]
fn zero_target_at_zero_rate_still_needs_an_input() {
    let pay = [(0, 1)];
    let script = witness_script();
    compare(BINARY, b'D', &request(&[], &pay, 0, 0, 0, &script), None);
    let coin = Coin::new(0, 0, 0, 0);
    let Outcome::Funded(d) = run(&[coin], &pay, 0, 0, 0, &script) else {
        panic!()
    };
    assert_eq!((d.indices, d.total, d.fee, d.change), (vec![0], 0, 0, None));
}

#[test]
fn weight_limit_keeps_large_change_out_of_the_fee() {
    // The transaction without change occupies exactly 4,000,000 WU.
    let pick = |value, len| {
        run(
            &[Coin::new(0, value, 0, 0)],
            &[(1000, len)],
            42,
            0,
            3000,
            &witness_script(),
        )
    };
    let Outcome::Funded(s) = pick(1000, 999936) else {
        panic!()
    };
    assert_eq!(s.weight, 4_000_000);
    assert_eq!(pick(1294, 999936), Outcome::WeightLimit);
    assert_eq!(pick(1000, 999937), Outcome::WeightLimit);
}

#[test]
fn reject_malformed_requests_even_after_a_fundable_candidate() {
    let reject = |coins: &[Coin], payments: &[(u64, u64)], script: &[u8]| {
        compare(
            BINARY,
            b'D',
            &request(coins, payments, 42, 1000, 3000, script),
            None,
        );
    };
    let a = Coin::new(0, 20000, 0, 66);
    let pay = [(10000, 34)];
    let script = witness_script();
    for bad in [
        Coin::new(0, 1, 0, 0),
        Coin::new(u32::MAX, 1, 0, 0),
        Coin::new(2, MONEY, 0, 0),
        Coin::new(3, 1, 1000000, 0),
    ] {
        // Seed 42 draws index 1 first. Coin a alone covers the payment and fee.
        reject(&[bad, a], &pay, &script);
    }
    reject(&[a], &[], &script);
    reject(&[a], &[(MONEY, 34), (1, 0)], &script);
    reject(&[a], &[(1, u64::MAX)], &script);
    reject(&[a], &pay, &[]);
    reject(&[a], &pay, &[0x6a, 0]);
    reject(&[a], &pay, &[0x51; 10001]);
}

#[test]
fn core_accepts_seeded_draw_and_change() {
    assert!(std::process::Command::new("python3")
        .args(["-B", "../tests/regtest/srd.py", BINARY])
        .status()
        .expect("run isolated Core draw checks")
        .success());
}
