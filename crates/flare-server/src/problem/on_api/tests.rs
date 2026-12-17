use super::super::{Code, Problem};
use flare_contract::ApiCode;

const ORIGIN: &str = "https://flare.example.org";

#[test]
fn each_refusal_before_or_around_an_api_route_has_one_api_code_with_the_same_status() {
    for (code, on_api) in [
        (Code::NotFound, ApiCode::NotFound),
        (Code::MethodNotAllowed, ApiCode::MethodNotAllowed),
        (Code::Host, ApiCode::WrongHost),
        (Code::Peer, ApiCode::NotThisMachine),
        (Code::Origin, ApiCode::WrongOrigin),
        (Code::CrossSite, ApiCode::WrongOrigin),
        (Code::Framed, ApiCode::WrongOrigin),
        (Code::HeadersTooLarge, ApiCode::HeadersTooLarge),
        (Code::BodyTooLarge, ApiCode::BodyTooLarge),
        (Code::UploadTooLarge, ApiCode::UploadTooLarge),
        (Code::Slow, ApiCode::SlowBody),
        (Code::BadBody, ApiCode::UnreadableBody),
        (Code::BadCredential, ApiCode::BadCredential),
        (Code::ServerBusy, ApiCode::ServerBusy),
        (Code::Deadline, ApiCode::ServerDeadline),
        (Code::Fault, ApiCode::ServerFault),
    ] {
        assert_eq!(code.on_api(), Some(on_api), "{}", code.text());
        assert_eq!(code.status().as_u16(), on_api.status(), "{}", code.text());
    }
}

#[test]
fn a_refusal_that_only_a_page_gives_answers_an_api_path_as_a_fault() {
    assert_eq!(Code::SignInNeeded.on_api(), None);
    let reply = Problem::from(Code::SignInNeeded).api_reply(ORIGIN);
    assert_eq!(reply.status().as_u16(), ApiCode::ServerFault.status());
}
