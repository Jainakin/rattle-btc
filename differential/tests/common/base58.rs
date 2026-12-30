use bitcoin_hashes::sha256d;

// Divide the big-endian byte string by 58 repeatedly. Preserve each leading zero.
pub fn base58check(payload: &[u8]) -> Vec<u8> {
    let digest = sha256d::Hash::hash(payload).to_byte_array();
    let mut bytes = [payload, &digest[..4]].concat();
    let zeroes = bytes.iter().take_while(|&&x| x == 0).count();
    let mut digits = vec![];
    let mut start = zeroes;
    while start < bytes.len() {
        let mut remainder = 0u16;
        for byte in &mut bytes[start..] {
            let value = remainder * 256 + u16::from(*byte);
            *byte = (value / 58) as u8;
            remainder = value % 58;
        }
        digits.push(
            b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz"[usize::from(remainder)],
        );
        if bytes[start] == 0 {
            start += 1;
        }
    }
    digits.extend(vec![b'1'; zeroes]);
    digits.reverse();
    digits
}
