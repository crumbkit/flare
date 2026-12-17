//! What `flare login` and the site's `/cli/login` page agree on.

/// The characters of the code that `flare login` prints and the
/// confirmation page shows: letters and digits with no 0, O, 1, I or L, so
/// no two look alike. The command draws its code from them, and the site
/// draws no page for a code with any other character.
pub const LOGIN_CODE_ALPHABET: &[u8] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";
