use super::Nonce;
use crumbkit::hex;

#[test]
fn a_new_nonce_is_32_hex_digits() {
    let nonce = Nonce::new().unwrap();
    assert_eq!(nonce.as_str().len(), 32);
    assert!(
        nonce
            .as_str()
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')),
        "{nonce:?}"
    );
}

#[test]
fn two_new_nonces_differ() {
    assert_ne!(Nonce::new().unwrap(), Nonce::new().unwrap());
}

#[test]
fn hex_writes_each_byte_as_two_lower_case_digits() {
    assert_eq!(hex(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
}

#[test]
fn hex_writes_every_byte_value_as_flares_own_digit_table_did() {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    for byte in 0..=u8::MAX {
        let digit = |nibble: u8| char::from(*DIGITS.get(usize::from(nibble)).unwrap());
        let (high, low) = (digit(byte >> 4), digit(byte & 0x0f));
        assert_eq!(hex(&[byte]), format!("{high}{low}"), "{byte}");
    }
}
