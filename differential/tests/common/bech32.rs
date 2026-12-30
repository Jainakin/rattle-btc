pub const CHARS: &[u8; 32] = b"qpzry9x8gf2tvdw0s3jn54khce6mua7l";

// BIP173 HRP expansion and polynomial division, with the BIP350 final residue.
pub fn bech32(hrp: &[u8], words: &[u8], m: bool) -> Vec<u8> {
    let mut check = 1u32;
    let stream = hrp
        .iter()
        .map(|b| b >> 5)
        .chain([0])
        .chain(hrp.iter().map(|b| b & 31))
        .chain(words.iter().copied())
        .chain([0; 6]);
    for word in stream {
        let top = check >> 25;
        check = ((check << 5) & 0x3fffffff) | u32::from(word);
        for (i, polynomial) in [0x3b6a57b2, 0x26508e6d, 0x1ea119fa, 0x3d4233dd, 0x2a1462b3]
            .iter()
            .enumerate()
        {
            if top & (1 << i) != 0 {
                check ^= polynomial;
            }
        }
    }
    check ^= if m { 0x2bc830a3 } else { 1 };
    let mut out = hrp.to_vec();
    out.push(b'1');
    out.extend(words.iter().map(|&word| CHARS[usize::from(word)]));
    out.extend(
        (0..6)
            .rev()
            .map(|i| CHARS[((check >> (5 * i)) & 31) as usize]),
    );
    out
}

pub fn program_words(version: u8, program: &[u8]) -> Vec<u8> {
    let bits: Vec<_> = program
        .iter()
        .flat_map(|b| (0..8).rev().map(move |i| (b >> i) & 1))
        .collect();
    let mut words = vec![version];
    for chunk in bits.chunks(5) {
        words.push(
            chunk
                .iter()
                .enumerate()
                .map(|(i, bit)| bit << (4 - i))
                .sum(),
        );
    }
    words
}
