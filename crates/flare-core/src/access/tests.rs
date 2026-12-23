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
    let list = RequestList::newest(vec![request(5), request(9), request(7)]);
    let times: Vec<u64> = list.items.iter().map(|one| one.asked.as_secs()).collect();
    assert_eq!(times, [9, 7, 5]);
    assert!(!list.more);
}

#[test]
fn an_ask_answers_the_request_the_store_holds_whether_sent_or_not() {
    let first = request(5);
    assert_eq!(Asked::Sent(first.clone()).request(), Some(&first));
    assert_eq!(Asked::AlreadySent(first.clone()).request(), Some(&first));
    assert_eq!(Asked::LimitReached.request(), None);
}

#[test]
fn a_list_of_one_more_than_a_hundred_keeps_the_newest_hundred_and_says_more_exist() {
    let list = RequestList::newest((0..101).map(request).collect());
    assert_eq!(list.items.len(), 100);
    assert!(list.more);
    assert_eq!(list.items.last().map(|one| one.asked.as_secs()), Some(1));
}

#[test]
fn a_requests_day_is_the_utc_day_it_was_made_on() {
    assert_eq!(request(0).day(), 0);
    assert_eq!(request(86_399).day(), 0);
    assert_eq!(request(86_400).day(), 1);
    assert_eq!(
        request(86_400 * 3 + 5).day_start(),
        Timestamp::from_secs(86_400 * 3)
    );
}
