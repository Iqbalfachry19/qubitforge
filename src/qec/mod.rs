//! Quantum Error Correction (QEC) subsystem.
//!
//! # Important Distinction
//! - The 3-bit repetition-code functions at the top level of this module
//!   (`syndrome`, `decode_bit_flip`, `correct`, `run_demo`) form a
//!   **pedagogical classical bit-flip decoding model**.
//! - [`repetition`] generates genuine multi-round quantum Z-basis syndrome
//!   extraction circuits with `DETECTOR` / `OBSERVABLE_INCLUDE` annotations
//!   for Stim and PyMatching MWPM decoding (still bit-flip/`X`-error only).
//!
//! - [`surface`] generates rotated planar surface-code memory-Z circuits
//!   (with verified stabilizer commutation) for Stim and PyMatching MWPM.

pub mod decoder;
pub mod repetition;
pub mod resource;
pub mod surface;

/// Compute the 2-bit parity syndrome `[d0 ⊕ d1, d1 ⊕ d2]` for a 3-bit codeword.
pub fn syndrome(data: [u8; 3]) -> [u8; 2] {
    [data[0] ^ data[1], data[1] ^ data[2]]
}

/// Decode a 2-bit syndrome to the most likely single bit-flip location.
pub fn decode_bit_flip(s: [u8; 2]) -> Option<usize> {
    match s {
        [0, 0] => None,    // no single bit-flip error detected
        [1, 0] => Some(0), // error on bit 0
        [1, 1] => Some(1), // error on bit 1
        [0, 1] => Some(2), // error on bit 2
        _ => unreachable!("syndrome elements must be 0 or 1"),
    }
}

/// Inject a single bit-flip error on the specified data qubit index (`0..=2`).
pub fn inject_bit_flip(data: [u8; 3], index: usize) -> [u8; 3] {
    assert!(index < 3, "data index must be 0, 1, or 2");
    let mut corrupted = data;
    corrupted[index] ^= 1;
    corrupted
}

/// Apply syndrome extraction, lookup decoding, and recovery to a 3-bit codeword.
pub fn correct(data: [u8; 3]) -> [u8; 3] {
    let s = syndrome(data);
    let mut corrected = data;
    if let Some(bit) = decode_bit_flip(s) {
        corrected[bit] ^= 1;
    }
    corrected
}

/// Run the educational 3-bit repetition-code bit-flip demonstration.
pub fn run_demo() {
    let encoded_logical_zero = [0, 0, 0];
    let corrupted = inject_bit_flip(encoded_logical_zero, 1);
    let s = syndrome(corrupted);
    let corrected = correct(corrupted);

    println!("3-bit repetition-code demonstration (classical bit-flip model)");
    println!("encoded logical 0 : {:?}", encoded_logical_zero);
    println!("corrupted data    : {:?}", corrupted);
    println!("measured syndrome : {:?}", s);
    println!("decoded error bit : {:?}", decode_bit_flip(s));
    println!("corrected data    : {:?}", corrected);
    println!(
        "recovered logical : {}",
        if corrected == [0, 0, 0] {
            "0"
        } else {
            "not 0"
        }
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrects_each_single_bit_flip_for_logical_zero() {
        for bit in 0..3 {
            let bad = inject_bit_flip([0, 0, 0], bit);
            assert_eq!(correct(bad), [0, 0, 0]);
        }
    }

    #[test]
    fn corrects_each_single_bit_flip_for_logical_one() {
        for bit in 0..3 {
            let bad = inject_bit_flip([1, 1, 1], bit);
            assert_eq!(correct(bad), [1, 1, 1]);
        }
    }

    #[test]
    fn leaves_uncorrupted_codewords_unchanged() {
        assert_eq!(correct([0, 0, 0]), [0, 0, 0]);
        assert_eq!(correct([1, 1, 1]), [1, 1, 1]);
    }

    #[test]
    fn fails_on_weight_two_error_as_expected() {
        // A distance-3 repetition code cannot correct weight-2 bit flips:
        // flipping bits 0 and 1 yields [1, 1, 0], decoded as a flip on bit 2 -> [1, 1, 1].
        assert_eq!(correct([1, 1, 0]), [1, 1, 1]);
    }
}
