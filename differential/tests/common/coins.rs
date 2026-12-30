pub const BINARY: &str = "../bazel-bin/differential/coinselect/coinselect";
pub const MONEY: u64 = 2_100_000_000_000_000;

#[derive(Clone, Copy, Debug)]
pub struct Coin {
    pub id: u32,
    pub value: u64,
    pub script: u64,
    pub witness: u64,
}

impl Coin {
    pub fn new(id: u32, value: u64, script: u64, witness: u64) -> Self {
        Self {
            id,
            value,
            script,
            witness,
        }
    }
}

pub fn append_request(bytes: &mut Vec<u8>, coins: &[Coin], payments: &[(u64, u64)]) {
    bytes.extend((payments.len() as u64).to_be_bytes());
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
}
