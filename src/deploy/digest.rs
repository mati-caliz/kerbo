// Lo que comparten MD5 y SHA-256 (las dos construcciones Merkle-Damgård de 64 bytes por bloque): el
// relleno con el largo en bits, el plegado de los bloques sobre el estado y el estado en hexadecimal.
// Cada una pone su estado inicial, su compresión y el orden de los bytes.
pub const BLOCK_BYTES: usize = 64;
const LENGTH_OFFSET: usize = 56;
const PADDING_START: u8 = 0x80;
const BITS_PER_BYTE: u64 = 8;
const HIGH_NIBBLE_SHIFT: u8 = 4;
const LOW_NIBBLE: u8 = 0x0f;
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

#[derive(Debug, Clone, Copy)]
pub struct ByteOrder {
    pub length: fn(u64) -> [u8; 8],
    pub word: fn(u32) -> [u8; 4],
}

pub fn hex_digest<const WORDS: usize>(
    input: &[u8],
    (initial_state, order): ([u32; WORDS], &ByteOrder),
    compress: impl FnMut([u32; WORDS], &[u8; BLOCK_BYTES]) -> [u32; WORDS],
) -> String {
    let bit_length = u64::try_from(input.len())
        .unwrap_or(u64::MAX)
        .wrapping_mul(BITS_PER_BYTE);
    let mut message = input.to_vec();
    message.push(PADDING_START);
    while message.len() % BLOCK_BYTES != LENGTH_OFFSET {
        message.push(0);
    }
    message.extend_from_slice(&(order.length)(bit_length));
    let state = message
        .as_chunks::<BLOCK_BYTES>()
        .0
        .iter()
        .fold(initial_state, compress);
    let mut digest = String::new();
    for byte in state.iter().flat_map(|word| (order.word)(*word)) {
        digest.push(hex_digit(byte >> HIGH_NIBBLE_SHIFT));
        digest.push(hex_digit(byte & LOW_NIBBLE));
    }
    digest
}

fn hex_digit(nibble: u8) -> char {
    HEX_DIGITS
        .get(usize::from(nibble))
        .copied()
        .map_or('0', char::from)
}
