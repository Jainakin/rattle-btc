mod common;

use bdk_coin_select::{
    Candidate, CoinSelector, DrainWeights, FeeRate, TargetOutputs, TR_DUST_RELAY_MIN_VALUE,
};
use common::{accepted, compare};
use psbt_v2::bitcoin::{
    absolute, consensus::serialize, transaction, Amount, ScriptBuf, Transaction, TxIn, TxOut,
    Witness,
};

const BINARY: &str = "../bazel-bin/differential/fees/fees";

#[track_caller]
fn check(op: u8, fields: &[u64], expected: u64) {
    let request: Vec<_> = fields.iter().flat_map(|n| n.to_be_bytes()).collect();
    assert_eq!(accepted(BINARY, op, &request), expected.to_be_bytes());
}

#[test]
fn bdk_fees_by_vsize_and_weight() {
    for rate in [1_u64, 3, 42] {
        let bdk = FeeRate::from_sat_per_vb(rate as f32);
        for wu in 228..=231 {
            check(b'F', &[rate * 1000, wu], bdk.implied_fee(wu));
            check(b'W', &[rate * 1000, wu], bdk.implied_fee_wu(wu));
        }
    }
}

#[test]
fn bdk_taproot_change_and_dust() {
    let change = DrainWeights::TR_KEYSPEND;
    check(b'I', &[0, 66], Candidate::new_tr_keyspend(1_000).weight);
    check(b'O', &[34], change.output_weight);
    for n in [251, 252, 253, 65_535] {
        for (now, later) in [(3_000_u64, 2_000_u64), (1_500, 1_500)] {
            let current = FeeRate::from_sat_per_vb(now as f32 / 1000.0);
            let long_term = FeeRate::from_sat_per_vb(later as f32 / 1000.0);
            let creation = change.waste(current, FeeRate::ZERO, n).ceil() as u64;
            let cost = creation.checked_add(change.spend_fee(long_term)).unwrap();
            check(b'C', &[now, later, n as u64, 34, 0, 66], cost);
        }
    }

    let mut request = 3_000_u64.to_be_bytes().to_vec();
    request.extend([0x51, 0x20]);
    request.extend([0x42; 32]);
    compare(
        BINARY,
        b'D',
        &request,
        Some(&TR_DUST_RELAY_MIN_VALUE.to_be_bytes()),
    );
}

fn check_transaction(input: Vec<TxIn>, output: Vec<TxOut>) {
    let mut fields = vec![input.len() as u64];
    let mut candidates = Vec::new();
    for txin in &input {
        let is_segwit = !txin.witness.is_empty();
        let (weight, witness_len) = if is_segwit {
            (txin.segwit_weight(), serialize(&txin.witness).len())
        } else {
            (txin.legacy_weight(), 0)
        };
        fields.extend([txin.script_sig.len() as u64, witness_len as u64]);
        candidates.push(Candidate {
            input_count: 1,
            value: 1_000,
            weight: weight.to_wu(),
            is_segwit,
        });
    }
    fields.extend(output.iter().map(|o| o.script_pubkey.len() as u64));
    let outputs = TargetOutputs::fund_outputs(
        output
            .iter()
            .map(|o| (o.weight().to_wu(), o.value.to_sat())),
    );
    let mut selection = CoinSelector::new(&candidates);
    selection.select_all();
    let bdk = selection.weight(outputs, DrainWeights::NONE);

    let mut tx = Transaction {
        version: transaction::Version::TWO,
        lock_time: absolute::LockTime::ZERO,
        input,
        output,
    };
    let full = serialize(&tx).len();
    for txin in &mut tx.input {
        txin.witness = Witness::new();
    }
    let stripped = serialize(&tx).len();
    assert_eq!(bdk, (3 * stripped + full) as u64);
    check(b'T', &fields, bdk);
}

#[test]
fn bdk_and_serialized_transaction_weights() {
    let legacy = TxIn {
        script_sig: ScriptBuf::from_bytes(vec![0x51; 107]),
        ..TxIn::default()
    };
    let taproot = TxIn {
        witness: Witness::from_slice(&[[0x42; 64]]),
        ..TxIn::default()
    };
    let out = TxOut {
        value: Amount::from_sat(500),
        script_pubkey: ScriptBuf::from_bytes(vec![0x51; 34]),
    };
    check_transaction(vec![legacy.clone()], vec![out.clone()]);
    check_transaction(vec![taproot.clone()], vec![out.clone()]);
    for n in [252, 253] {
        let mut inputs = vec![legacy.clone(); n];
        inputs[n - 1] = taproot.clone();
        check_transaction(inputs, vec![out.clone()]);
        check_transaction(vec![taproot.clone(), legacy.clone()], vec![out.clone(); n]);
        let nested = TxIn {
            script_sig: ScriptBuf::from_bytes(vec![0x51; n]),
            witness: Witness::from_slice(&[vec![], vec![0x42; n]]),
            ..TxIn::default()
        };
        let large = TxOut {
            script_pubkey: ScriptBuf::from_bytes(vec![0x51; n]),
            ..out.clone()
        };
        check_transaction(vec![nested, taproot.clone()], vec![large]);
    }
}

#[test]
fn checked_fees_cover_all_residues_and_the_money_limit() {
    const LIMIT: u128 = 2_100_000_000_000_000;
    let boundary = (LIMIT * 4000) as u64;
    for (rate, wu) in [
        (0_u64, u64::MAX),
        (u64::MAX, 0),
        (u64::MAX, 1),
        (u64::MAX, u64::MAX),
        (1, boundary - 1),
        (1, boundary),
        (1, boundary + 1),
        (1, 3999),
        (1, 4000),
        (1, 4001),
        (1001, 230),
        (1250, 229),
        (2000, 231),
        (999, u64::MAX),
    ] {
        let vb = wu.div_ceil(4);
        check(b'V', &[wu], vb);
        let payload = [rate.to_be_bytes(), wu.to_be_bytes()].concat();
        for (op, units, denominator) in [(b'F', vb, 1000), (b'W', wu, 4000)] {
            let product = u128::from(rate) * u128::from(units);
            let sat = product.div_ceil(denominator);
            if sat <= LIMIT {
                let paid = (sat as u64).to_be_bytes();
                compare(BINARY, op, &payload, Some(&paid));
            } else {
                compare(BINARY, op, &payload, None);
            }
        }
    }
}

#[test]
fn compact_size_and_overflow_boundaries() {
    for (n, prefix) in [
        (0, 1),
        (252, 1),
        (253, 3),
        (65_535, 3),
        (65_536, 5),
        (u32::MAX as u64, 5),
        (u32::MAX as u64 + 1, 9),
    ] {
        check(b'O', &[n], (8 + prefix + n) * 4);
        check(b'I', &[n, 0], (40 + prefix + n) * 4);
    }
    check(b'C', &[1000, 0, u32::MAX as u64, 34, 0, 66], 47);
    // Each part fits MoneyRange, their sum exceeds it.
    let expensive = 30_000_000_000_000_000;
    check(b'C', &[expensive, 0, 0, 34, 0, 66], 1_290_000_000_000_000);
    check(b'C', &[0, expensive, 0, 34, 0, 66], 1_725_000_000_000_000);
    for (op, fields) in [
        (b'O', &[u64::MAX][..]),
        (b'I', &[0, 1]),
        (b'I', &[0, u64::MAX]),
        (b'T', &[1, 0, u64::MAX - 164]),
        (b'T', &[u64::MAX]),
        (b'C', &[1, 1, u64::MAX, 34, 0, 66]),
        (b'C', &[expensive, expensive, 0, 34, 0, 66]),
    ] {
        let bytes: Vec<_> = fields.iter().flat_map(|n| n.to_be_bytes()).collect();
        compare(BINARY, op, &bytes, None);
    }
}

#[test]
fn dust_uses_core_script_and_rounding_rules() {
    // Core 32.2 policy.cpp GetDustThreshold and script.cpp IsWitnessProgram.
    for (script, sat) in [
        (vec![], 471_u64),
        (vec![0x6a, 0x4c], 0),
        (vec![0; 252], 1227),
        (vec![0; 253], 1236),
        (vec![0; 10_000], 30_477),
        (vec![0; 10_001], 0),
        (vec![0, 1, 0], 480),
        (vec![0, 2, 0, 0], 240),
        (vec![0x50, 2, 0, 0], 483),
        (vec![0x51, 2, 0, 0], 240),
        (vec![0x60, 2, 0, 0], 240),
        (vec![0x61, 2, 0, 0], 483),
        ([vec![0x60, 40], vec![1; 40]].concat(), 354),
        ([vec![0x60, 41], vec![1; 41]].concat(), 600),
    ] {
        let mut request = 3000_u64.to_be_bytes().to_vec();
        request.extend(script);
        compare(BINARY, b'D', &request, Some(&sat.to_be_bytes()));
    }
    // Separate Core regtest runs with explicit dustrelayfee.
    for (rate, sat) in [(0_u64, 0_u64), (1, 1), (3000, 294), (3001, 295)] {
        let mut request = rate.to_be_bytes().to_vec();
        request.extend([0, 20]);
        request.extend([1; 20]);
        compare(BINARY, b'D', &request, Some(&sat.to_be_bytes()));
    }
    compare(BINARY, b'D', &u64::MAX.to_be_bytes(), None);
}

#[test]
fn core_dust_relay_boundaries() {
    let status = std::process::Command::new("python3")
        .args(["-B", "../tests/regtest/fees.py", BINARY])
        .status()
        .expect("start isolated Core dust checks");
    assert!(status.success(), "Core dust checks failed with {status}");
}
