//! The pairing PIN's shape: the alphabet and the length of the
//! secret persisted as `web-pin` in the state dir (0600). The
//! web endpoint draws and loads it, the backup restore validates
//! an uploaded one against the same rule — one spelling of the
//! shape for both.

/// the PIN's alphabet: no `I` `O` `0` `1` — read aloud over the phone
pub const PIN_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// the PIN's length
pub const PIN_LEN: usize = 8;

/// is this a well-formed PIN (exactly [`PIN_LEN`] characters of
/// [`PIN_ALPHABET`])? File content is trimmed before the check —
/// a trailing newline from another editor is fine
pub fn is_well_formed(pin: &str) -> bool {
    let pin = pin.trim();
    pin.len() == PIN_LEN && pin.bytes().all(|b| PIN_ALPHABET.contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shape_is_eight_read_aloud_characters() {
        assert!(is_well_formed("ABCD2345"));
        assert!(is_well_formed("ABCD2345\n"), "a trailing newline is fine");
        assert!(!is_well_formed("abcd2345"), "lowercase");
        assert!(!is_well_formed("ABCD234"), "too short");
        assert!(!is_well_formed("ABCD23456"), "too long");
        for confusing in ["I", "O", "0", "1"] {
            let pin = format!("AB{confusing}D2345");
            assert!(!is_well_formed(&pin), "{pin}");
        }
    }
}
