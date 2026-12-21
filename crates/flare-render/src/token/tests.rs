use super::FormToken;
use secrecy::ExposeSecret as _;

#[test]
fn a_form_tokens_debug_output_hides_the_token_and_the_server_reads_it_back() {
    let token = FormToken::new("s3cret-token");
    assert!(!format!("{token:?}").contains("s3cret"));
    assert_eq!(token.expose_secret(), "s3cret-token");
}
