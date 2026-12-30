#[path = "common/policies_bdk.rs"]
mod bdk;
#[path = "common/coins.rs"]
mod coins;
mod common;

use coins::{append_request, Coin, BINARY, MONEY};
use common::{accepted, compare};

const REQUIRED: u8 = 1;
const EXCLUDED: u8 = 2;
const UNCONFIRMED: u8 = 4;

#[derive(Clone, Copy, Debug)]
struct Policy {
    rate: u64,
    relay: u64,
    allow_unconfirmed: bool,
    drain_all: bool,
    replace: Option<(u64, u64)>,
}

const STANDARD: Policy = Policy {
    rate: 1000,
    relay: 3000,
    allow_unconfirmed: false,
    drain_all: false,
    replace: None,
};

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
    rules: &[u8],
    payments: &[(u64, u64)],
    script: &[u8],
    policy: Policy,
) -> Vec<u8> {
    let (old, increment) = policy.replace.unwrap_or_default();
    let mut bytes: Vec<_> = [
        policy.rate,
        policy.relay,
        policy.allow_unconfirmed as u64,
        policy.drain_all as u64,
        policy.replace.is_some() as u64,
        old,
        increment,
        script.len() as u64,
    ]
    .into_iter()
    .flat_map(u64::to_be_bytes)
    .collect();
    bytes.extend(script);
    bytes.extend((rules.len() as u64).to_be_bytes());
    bytes.extend(rules);
    append_request(&mut bytes, coins, payments);
    bytes
}

#[track_caller]
fn run(
    coins: &[Coin],
    rules: &[u8],
    payments: &[(u64, u64)],
    script: &[u8],
    policy: Policy,
) -> Outcome {
    let reply = accepted(
        BINARY,
        b'P',
        &request(coins, rules, payments, script, policy),
    );
    let word = |bytes: &[u8]| u64::from_be_bytes(bytes.try_into().unwrap());
    match word(&reply[..8]) {
        1 => return Outcome::Insufficient(word(&reply[8..])),
        2 if reply.len() == 8 => return Outcome::WeightLimit,
        0 => (),
        status => panic!("unexpected policy result {status}"),
    }
    let [total, weight, fee, minimum_fee, value, len] =
        std::array::from_fn(|i| word(&reply[8 * (i + 1)..8 * (i + 2)]));
    let (destination, tail) = reply[56..].split_at(usize::try_from(len).unwrap());
    let indices: Vec<_> = tail
        .chunks(8)
        .map(|b| usize::try_from(word(b)).unwrap())
        .collect();
    assert!(!indices.is_empty() && indices.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(total, indices.iter().map(|&i| coins[i].value).sum::<u64>());
    for (i, flag) in rules.iter().enumerate() {
        let included = indices.contains(&i);
        let eligible =
            flag & EXCLUDED == 0 && (policy.allow_unconfirmed || flag & UNCONFIRMED == 0);
        assert!(!included || eligible);
        assert!(included || (flag & REQUIRED == 0 && !(policy.drain_all && eligible)));
    }
    let charge = |rate: u64| (u128::from(weight.div_ceil(4)) * u128::from(rate)).div_ceil(1000);
    let bump = policy
        .replace
        .map_or(0, |(old, r)| u128::from(old) + charge(r));
    assert!(weight <= 4_000_000 && fee >= minimum_fee);
    assert_eq!(u128::from(minimum_fee), charge(policy.rate).max(bump));
    assert_eq!(
        total,
        payments.iter().map(|p| p.0).sum::<u64>() + value + fee
    );
    let change = if value == 0 {
        assert!(!policy.drain_all && destination.is_empty());
        None
    } else {
        assert_eq!(fee, minimum_fee);
        assert_eq!(destination, script);
        Some((value, destination.to_vec()))
    };
    Outcome::Funded(Draw {
        indices,
        total,
        weight,
        fee,
        minimum_fee,
        change,
    })
}

fn taproot() -> [u8; 34] {
    let mut script = [0x42; 34];
    script[..2].copy_from_slice(&[0x51, 32]);
    script
}

#[test]
fn include_uneconomic_required_inputs_even_when_the_first_coin_covers_everything() {
    let coins = [
        Coin::new(1, 30000, 0, 66),
        Coin::new(2, 50000, 0, 66),
        Coin::new(3, 1, 107, 0),
    ];
    let pay = [(10000, 34)];
    let rules = [UNCONFIRMED, EXCLUDED, REQUIRED];
    assert_eq!(
        run(&coins, &rules, &pay, &taproot(), STANDARD),
        Outcome::Insufficient(10200)
    );
    let allow = Policy {
        allow_unconfirmed: true,
        ..STANDARD
    };
    let Outcome::Funded(d) = run(&coins, &rules, &pay, &taproot(), allow) else {
        panic!()
    };
    assert_eq!(d.indices, [0, 2]);
    assert_eq!((d.total, d.weight, d.fee), (30001, 1209, 303));
    let Outcome::Funded(only) = run(&coins, &[0, REQUIRED, 0], &pay, &taproot(), STANDARD) else {
        panic!()
    };
    assert_eq!(only.indices, [1]);
}

#[test]
fn replacement_reprices_change_and_uses_the_larger_floor() {
    let policy = Policy {
        rate: 2001,
        replace: Some((270, 301)),
        ..STANDARD
    };
    let pick = |v| {
        run(
            &[Coin::new(0, v, 0, 66)],
            &[REQUIRED],
            &[(10000, 34)],
            &taproot(),
            policy,
        )
    };
    // 111 vB costs max(223, 270+34). 154 vB costs max(309, 270+47).
    assert_eq!(pick(10303), Outcome::Insufficient(1));
    for (value, minimum_fee, fee, change) in [
        (10304, 304, 304, None),
        (10646, 304, 646, None),
        (10647, 317, 317, Some(330)),
    ] {
        let Outcome::Funded(d) = pick(value) else {
            panic!()
        };
        assert_eq!(
            (d.minimum_fee, d.fee, d.change.map(|c| c.0)),
            (minimum_fee, fee, change)
        );
    }
    let switch = Policy {
        rate: 2000,
        replace: Some((135, 1000)),
        ..STANDARD
    };
    // 135+111 wins without change, but 2*154 wins with it.
    let Outcome::Funded(d) = run(
        &[Coin::new(0, 10638, 0, 66)],
        &[0],
        &[(10000, 34)],
        &taproot(),
        switch,
    ) else {
        panic!()
    };
    assert_eq!((d.fee, d.change), (308, Some((330, taproot().to_vec()))));
}

#[test]
fn drain_needs_a_positive_non_dust_destination() {
    let drain = Policy {
        drain_all: true,
        ..STANDARD
    };
    let pick = |v, policy| run(&[Coin::new(4, v, 0, 66)], &[0], &[], &taproot(), policy);
    assert_eq!(pick(440, drain), Outcome::Insufficient(1));
    let Outcome::Funded(d) = pick(441, drain) else {
        panic!()
    };
    assert_eq!(
        (d.total, d.fee, d.change),
        (441, 111, Some((330, taproot().to_vec())))
    );
    assert_eq!(
        pick(111, Policy { relay: 0, ..drain }),
        Outcome::Insufficient(1)
    );
    let coins = [
        Coin::new(0, 1000, 0, 66),
        Coin::new(1, 1, 107, 0),
        Coin::new(2, 9000, 0, 66),
    ];
    let Outcome::Funded(d) = run(&coins, &[0, 0, EXCLUDED], &[], &taproot(), drain) else {
        panic!()
    };
    assert_eq!(d.indices, [0, 1]);
    assert_eq!(d.total, 1001);
    assert_eq!(
        run(
            &coins,
            &[EXCLUDED, EXCLUDED, UNCONFIRMED],
            &[],
            &taproot(),
            drain
        ),
        Outcome::Insufficient(383)
    );
}

#[test]
fn reject_conflicts_misalignment_and_arithmetic_overflow() {
    let coins = [Coin::new(0, 20000, 0, 66), Coin::new(1, 20000, 0, 66)];
    let reject = |rules: &[u8], payments: &[(u64, u64)], script: &[u8], policy| {
        compare(
            BINARY,
            b'P',
            &request(&coins, rules, payments, script, policy),
            None,
        );
    };
    let pay = [(10000, 34)];
    for rules in [
        &[0][..],
        &[0, 0, 0],
        &[0, REQUIRED | EXCLUDED],
        &[0, REQUIRED | UNCONFIRMED],
    ] {
        reject(rules, &pay, &taproot(), STANDARD);
    }
    reject(&[0, 0], &[], &taproot(), STANDARD);
    reject(
        &[0, 0],
        &pay,
        &[0x6a],
        Policy {
            drain_all: true,
            ..STANDARD
        },
    );
    for replacement in [(MONEY, 1), (1, u64::MAX)] {
        reject(
            &[0, 0],
            &pay,
            &taproot(),
            Policy {
                replace: Some(replacement),
                ..STANDARD
            },
        );
    }
    let huge = [Coin::new(0, 20000, 999900, 0), Coin::new(1, 20000, 107, 0)];
    assert_eq!(
        run(&huge, &[REQUIRED, REQUIRED], &pay, &taproot(), STANDARD),
        Outcome::WeightLimit
    );
}

#[test]
fn core_checks_policy_replacement_and_drain() {
    assert!(std::process::Command::new("python3")
        .args(["-B", "../tests/regtest/policies.py", BINARY])
        .status()
        .expect("run isolated Core policy checks")
        .success());
}
