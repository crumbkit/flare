use super::*;

fn request(asked: u64) -> AccessRequest {
    AccessRequest::new(
        ShareId::from_random([1; 16]),
        PrincipalId::try_from("ana@example.org").unwrap(),
        PrincipalId::try_from("jo@example.org").unwrap(),
        Timestamp::from_secs(asked),
    )
}

#[test]
fn a_request_lives_for_thirty_days_and_not_a_second_longer() {
    let asked = request(1_000);
    assert_eq!(asked.expires(), Timestamp::from_secs(1_000 + 2_592_000));
    assert!(asked.lives_at(Timestamp::from_secs(1_000)));
    assert!(asked.lives_at(Timestamp::from_secs(1_000 + 2_591_999)));
    assert!(!asked.lives_at(Timestamp::from_secs(1_000 + 2_592_000)));
}

#[test]
fn a_list_orders_the_newest_request_first() {
    let mut list = vec![request(5), request(9), request(7)];
    list.sort_by(newest_first);
    let times: Vec<u64> = list.iter().map(|one| one.asked.as_secs()).collect();
    assert_eq!(times, [9, 7, 5]);
}

#[test]
fn an_ask_answers_the_request_the_store_holds_whether_sent_or_not() {
    let first = request(5);
    assert_eq!(Asked::Sent(first.clone()).request(), &first);
    assert_eq!(Asked::AlreadySent(first.clone()).request(), &first);
}
