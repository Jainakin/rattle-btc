#[path = "common/bnb_bdk.rs"]
mod bdk;
mod common;

use common::{accepted, compare};
use std::collections::BTreeSet;

const BINARY: &str = "../bazel-bin/differential/coinselect/coinselect";
const CHANGE: (u64, u64, u64) = (34, 0, 66);
const MONEY: u64 = 2_100_000_000_000_000;

#[derive(Clone, Copy, Debug)]
struct Coin {
    id: u32,
    value: u64,
    script: u64,
    witness: u64,
}

impl Coin {
    fn new(id: u32, value: u64, script: u64, witness: u64) -> Self {
        Self {
            id,
            value,
            script,
            witness,
        }
    }
}

#[derive(Debug, PartialEq)]
struct Selection {
    indices: Vec<usize>,
    total: u64,
    weight: u64,
    fee: u64,
    minimum_fee: u64,
    cost_of_change: u64,
}

#[derive(Debug, PartialEq)]
struct Search {
    visited: u64,
    complete: bool,
    selection: Option<Selection>,
}

fn request(
    coins: &[Coin],
    payments: &[(u64, u64)],
    rate: u64,
    later: u64,
    change: (u64, u64, u64),
    budget: u64,
) -> Vec<u8> {
    let mut bytes: Vec<_> = [
        rate,
        later,
        change.0,
        change.1,
        change.2,
        budget,
        payments.len() as u64,
    ]
    .into_iter()
    .flat_map(u64::to_be_bytes)
    .collect();
    for &(value, len) in payments {
        bytes.extend(value.to_be_bytes());
        bytes.extend(len.to_be_bytes());
    }
    for c in coins {
        bytes.extend([0; 32]);
        bytes.extend(c.id.to_le_bytes());
        bytes.extend(c.value.to_be_bytes());
        bytes.extend(c.script.to_be_bytes());
        bytes.extend(c.witness.to_be_bytes());
    }
    bytes
}

fn run(
    coins: &[Coin],
    payments: &[(u64, u64)],
    rate: u64,
    later: u64,
    change: (u64, u64, u64),
    budget: u64,
) -> Search {
    let bytes = accepted(
        BINARY,
        b'B',
        &request(coins, payments, rate, later, change, budget),
    );
    let (words, tail) = bytes.as_chunks::<8>();
    assert!(tail.is_empty());
    let data: Vec<_> = words.iter().copied().map(u64::from_be_bytes).collect();
    let [visited, complete, rest @ ..] = data.as_slice() else {
        panic!("truncated result")
    };
    assert!(*visited <= budget && *complete <= 1);
    if *complete == 0 {
        assert_eq!(*visited, budget);
    }
    let selection = match rest {
        [] => None,
        [total, weight, fee, minimum_fee, cost, indices @ ..] if !indices.is_empty() => {
            let indices: Vec<_> = indices
                .iter()
                .map(|&i| usize::try_from(i).unwrap())
                .collect();
            let distinct: BTreeSet<_> = indices.iter().map(|&i| coins[i].id).collect();
            assert_eq!(distinct.len(), indices.len());
            assert_eq!(*total, indices.iter().map(|&i| coins[i].value).sum::<u64>());
            assert_eq!(*total, payments.iter().map(|p| p.0).sum::<u64>() + fee);
            assert!(*minimum_fee <= *fee && fee - minimum_fee <= *cost);
            Some(Selection {
                indices,
                total: *total,
                weight: *weight,
                fee: *fee,
                minimum_fee: *minimum_fee,
                cost_of_change: *cost,
            })
        }
        _ => panic!("malformed selection"),
    };
    Search {
        visited: *visited,
        complete: *complete == 1,
        selection,
    }
}

#[test]
fn cutoffs_are_distinct_from_exhaustion() {
    let coins = [Coin::new(3, 10_433, 0, 66), Coin::new(1, 10_603, 107, 0)];
    let select = |budget| run(&coins, &[(10_000, 34)], 3000, 4000, CHANGE, budget);
    for bound in [0, 1] {
        let search = select(bound);
        assert!(!search.complete && search.selection.is_none());
    }
    let early = select(2);
    assert!(!early.complete);
    assert_eq!(early.selection.unwrap().indices, [0]);
    let best = select(7);
    assert!(best.complete);
    assert_eq!(best.selection.unwrap().indices, [1]);
    for limit in 0..=7 {
        assert_eq!(select(limit), select(limit));
    }
    let poor: Vec<_> = (0..512).map(|id| Coin::new(id, 1, 0, 66)).collect();
    let miss = run(&poor, &[(1_000, 34)], 1000, 1000, CHANGE, 1);
    assert!(miss.complete && miss.selection.is_none());
}

#[test]
fn wire_outpoint_ties_and_adversarial_requests() {
    let coins = [Coin::new(1, 10_333, 0, 66), Coin::new(256, 10_333, 0, 66)];
    for order in [coins, [coins[1], coins[0]]] {
        let s = run(&order, &[(10_000, 34)], 3000, 1000, CHANGE, 8);
        let pick = s.selection.unwrap();
        assert_eq!(pick.indices.len(), 1);
        assert_eq!(order[pick.indices[0]].id, 256);
    }
    let reject = |coins: &[Coin], payments: &[(u64, u64)], change| {
        let req = request(coins, payments, 3000, 1000, change, 10);
        compare(BINARY, b'B', &req, None);
    };
    let pay = [(10_000, 34)];
    reject(&[coins[0], coins[1], Coin::new(1, 1, 107, 0)], &pay, CHANGE);
    reject(&[Coin::new(u32::MAX, 10_333, 0, 66)], &pay, CHANGE);
    reject(&[coins[0], Coin::new(7, MONEY, 0, 66)], &pay, CHANGE);
    reject(&coins, &[], CHANGE);
    reject(&coins, &[(MONEY, 34), (1, 0)], CHANGE);
    reject(&coins, &pay, (u64::MAX, 0, 66));
    reject(&coins, &[(1, u64::MAX)], CHANGE);
    let empty = run(&[], &pay, 3000, 1000, CHANGE, 1);
    assert!(empty.complete && empty.selection.is_none());
}

// Exhaustive oracle for small sets. All scripts and counts below fit one byte.
// The score is BDK waste multiplied by 4,000, so fractional satoshis survive.
type Score = (i128, u64, usize);
fn assess(selected: &[Coin], target: u64, now: u64, later: u64) -> Option<(Score, Selection)> {
    let has_witness = selected.iter().any(|c| c.witness > 0);
    let total = selected.iter().map(|c| c.value).sum::<u64>();
    let base = 4 + 1 + selected.iter().map(|c| 41 + c.script).sum::<u64>() + 1 + 43 + 4;
    let extra = if has_witness {
        2 + selected.iter().map(|c| c.witness.max(1)).sum::<u64>()
    } else {
        0
    };
    let weight = 4 * base + extra;
    let paid = total.checked_sub(target)?;
    let min = (weight.div_ceil(4) * now).div_ceil(1000);
    let excess = paid.checked_sub(min)?;
    let cost = (43 * now).div_ceil(1000) + (230 * later).div_ceil(4000);
    if excess > cost {
        return None;
    }
    let capture = i128::from(weight - 32 - 4 - 172);
    let waste = 4000 * i128::from(excess) + capture * (i128::from(now) - i128::from(later));
    Some((
        (waste, paid, selected.len()),
        Selection {
            indices: vec![],
            total,
            weight,
            fee: paid,
            minimum_fee: min,
            cost_of_change: cost,
        },
    ))
}

#[test]
fn exhaustive_quality_for_mixed_and_uneconomic_coins() {
    let mut matches = 0;
    let mut misses = 0;
    for seed in 0..48_u64 {
        let now = [0, 1, 750, 1000, 2001, 3000][seed as usize % 6];
        let later = [0, 500, 2000, 5100][seed as usize / 6 % 4];
        let coins: Vec<_> = (0..7_u32)
            .map(|id| {
                let (script, witness) = [(0, 66), (107, 0), (0, 108), (23, 108)][id as usize % 4];
                Coin::new(
                    id,
                    if id == 6 {
                        1
                    } else {
                        1500 + (seed * 911 + u64::from(id) * 1201) % 4109
                    },
                    script,
                    witness,
                )
            })
            .collect();
        let target = 8000 + seed * 31;
        let optimum = (1..1 << coins.len())
            .filter_map(|mask| {
                let set: Vec<_> = coins
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| mask & (1 << i) != 0)
                    .map(|(_, c)| *c)
                    .collect();
                assess(&set, target, now, later).map(|r| r.0)
            })
            .min();
        let outcome = run(&coins, &[(target, 34)], now, later, CHANGE, 255);
        assert!(outcome.complete);
        let observed = outcome.selection.map(|s| {
            let set: Vec<_> = s.indices.iter().map(|&i| coins[i]).collect();
            let (rank, mut expected) = assess(&set, target, now, later).unwrap();
            expected.indices = s.indices.clone();
            assert_eq!(s, expected);
            rank
        });
        assert_eq!(observed, optimum, "seed {seed}");
        if observed.is_some() {
            matches += 1;
        } else {
            misses += 1;
        }
    }
    assert!(matches > 0 && misses > 0);
}

#[test]
fn core_accepts_selected_outpoints() {
    let status = std::process::Command::new("python3")
        .args(["-B", "../tests/regtest/bnb.py", BINARY])
        .status()
        .expect("run isolated Core selection checks");
    assert!(status.success());
}

#[test]
fn count_growth_and_transaction_weight_limit() {
    // On the include-first path, the 253rd input needs two more count bytes.
    let coins: Vec<_> = (0..253).map(|id| Coin::new(id, 1000, 0, 0)).collect();
    let exact = run(&coins, &[(242_572, 34)], 1000, 0, CHANGE, 254);
    assert!(!exact.complete);
    let selected = exact.selection.unwrap();
    assert_eq!(selected.indices, (0..253).collect::<Vec<_>>());
    assert_eq!(selected.weight, 4 * (8 + 3 + 253 * 41 + 1 + 43));
    assert_eq!(selected.minimum_fee, 10_428);
    assert_eq!(selected.fee, selected.minimum_fee);
    let short = run(&coins, &[(242_573, 34)], 1000, 0, CHANGE, 254);
    assert!(short.selection.is_none());

    // With a five-byte script length the other fields occupy 64 stripped bytes.
    let boundary = |len| run(&coins[..1], &[(1000, len)], 0, 0, CHANGE, 3);
    assert_eq!(boundary(999_936).selection.unwrap().weight, 4_000_000);
    let over = boundary(999_937);
    assert!(over.complete && over.selection.is_none());
}
