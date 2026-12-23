//! Unit tests of the CLI's login state and the redirect that carries it.

use super::{LoginRedirect, LoginState};
use secrecy::SecretString;

#[test]
fn a_login_state_with_a_character_outside_the_rule_cannot_be_built() {
    let base = "a".repeat(16);
    for odd in ['&', '=', '#', '?', ' ', '%', '/', '.', '+', 'é', '\n'] {
        let state = format!("{base}{odd}");
        assert!(LoginState::try_from(state.as_str()).is_err(), "{state:?}");
    }
}

#[test]
fn a_login_state_shorter_than_16_or_longer_than_128_characters_cannot_be_built() {
    for length in [0, 1, 15, 129, 400] {
        let state = "a".repeat(length);
        assert!(LoginState::try_from(state.as_str()).is_err(), "{length}");
    }
}

#[test]
fn a_login_state_of_letters_digits_dashes_and_underscores_builds() {
    let every = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    for state in [every.to_owned(), "a".repeat(16), "Z9-_".repeat(32)] {
        let built = LoginState::try_from(state.as_str()).unwrap();
        assert_eq!(built.as_str(), state);
    }
}

#[test]
fn the_redirect_carries_the_state_and_the_code_to_the_loopback_listener() {
    let state = LoginState::try_from("teststate0123456789abcdef").unwrap();
    let code = SecretString::from("c0de".to_owned());
    let redirect = LoginRedirect::new(47_123, state, code);
    assert_eq!(
        redirect.location(),
        "http://127.0.0.1:47123/callback?code=c0de&state=teststate0123456789abcdef"
    );
}

#[test]
fn a_login_states_debug_output_gives_only_its_length() {
    let state = LoginState::try_from("teststate0123456789abcdef").unwrap();
    assert_eq!(format!("{state:?}"), "LoginState(<25 characters>)");
}
