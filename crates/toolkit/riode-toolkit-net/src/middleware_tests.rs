// Responsibility: Tests for the retry middleware — verdicts, Retry-After, exhaustion.

use super::*;
use crate::header::pair;
use crate::url::Url;
use crate::wire::Method;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

fn response(status: u16, headers: &[(&str, &str)]) -> WireResponse {
    WireResponse {
        status,
        headers: headers
            .iter()
            .map(|(name, value)| pair(name, value).expect("a legal header"))
            .collect(),
        body: Vec::new(),
        url: Url::parse("http://example.test/x").unwrap(),
    }
}

fn request() -> WireRequest {
    WireRequest {
        method: Method::Get,
        url: Url::parse("http://example.test/x").unwrap(),
        headers: Vec::new(),
        body: None,
    }
}

fn fixed_now(epoch_secs: u64) -> Arc<dyn Fn() -> SystemTime + Send + Sync> {
    Arc::new(move || UNIX_EPOCH + Duration::from_secs(epoch_secs))
}

struct ScriptTransport {
    script: Mutex<VecDeque<Result<WireResponse, NetError>>>,
    calls: AtomicUsize,
}

impl ScriptTransport {
    fn new(script: Vec<Result<WireResponse, NetError>>) -> Self {
        Self {
            script: Mutex::new(script.into()),
            calls: AtomicUsize::new(0),
        }
    }
}

impl Transport for ScriptTransport {
    fn exchange(
        &self,
        _request: &WireRequest,
        _cancel: &Cancel,
        _limits: Limits,
    ) -> Result<WireResponse, NetError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.script
            .lock()
            .unwrap()
            .pop_front()
            .expect("script exhausted")
    }
}

#[test]
fn non_2xx_with_no_retry_is_a_value() {
    let transport = ScriptTransport::new(vec![Ok(response(404, &[]))]);
    let policy = RetryPolicy::new();
    let result = exchange_with_retry()
        .policy(&policy)
        .transport(&transport)
        .request(&request())
        .cancel(&Cancel::never())
        .limits(Limits::default())
        .call();
    let response = result.expect("404 with Retry::None is a value, not an error");
    assert_eq!(response.status, 404);
    assert_eq!(
        transport.calls.load(Ordering::SeqCst),
        1,
        "no retry was run"
    );
}

#[test]
fn a_verdict_the_budget_cannot_pay_for_is_the_value_that_asked_for_it() {
    let transport = ScriptTransport::new(vec![
        Ok(response(503, &[("retry-after", "1")])),
        Ok(response(503, &[("retry-after", "1")])),
    ]);
    let waits = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&waits);
    let policy = RetryPolicy::new().with_wait(Arc::new(move |_| {
        counter.fetch_add(1, Ordering::SeqCst);
    }));
    let response = exchange_with_retry()
        .policy(&policy)
        .transport(&transport)
        .request(&request())
        .cancel(&Cancel::never())
        .limits(Limits::default())
        .call()
        .expect("a budget that is spent is not a failure: the last response is the answer");
    assert_eq!(response.status, 503);
    assert_eq!(
        waits.load(Ordering::SeqCst),
        1,
        "exactly one retry ran before stopping"
    );
    assert_eq!(
        transport.calls.load(Ordering::SeqCst),
        2,
        "two attempts, one wait"
    );
}

#[test]
fn a_budget_of_zero_does_not_retry_at_all() {
    let transport = ScriptTransport::new(vec![Ok(response(503, &[("retry-after", "1")]))]);
    let policy = RetryPolicy {
        max_retry_demands: 0,
        ..RetryPolicy::new()
    }
    .with_wait(Arc::new(|_| panic!("a zero budget waits for nothing")));
    let response = exchange_with_retry()
        .policy(&policy)
        .transport(&transport)
        .request(&request())
        .cancel(&Cancel::never())
        .limits(Limits::default())
        .call()
        .expect("the 503 is the value");
    assert_eq!(response.status, 503);
    assert_eq!(transport.calls.load(Ordering::SeqCst), 1);
}

#[test]
fn one_retry_then_success_is_ok() {
    let transport = ScriptTransport::new(vec![Ok(response(503, &[])), Ok(response(200, &[]))]);
    let policy = RetryPolicy::new().with_wait(Arc::new(|_| {}));
    let response = exchange_with_retry()
        .policy(&policy)
        .transport(&transport)
        .request(&request())
        .cancel(&Cancel::never())
        .limits(Limits::default())
        .call()
        .expect("one retry is within the default budget");
    assert_eq!(response.status, 200);
}

#[test]
fn past_http_date_means_zero_delay() {
    let past = response(503, &[("retry-after", "Wed, 21 Oct 2015 07:28:00 GMT")]);
    let now = fixed_now(1_700_000_000);
    assert_eq!(retry_after(&past, &*now), Some(Duration::ZERO));
}

#[test]
fn future_http_date_yields_epoch_minus_now() {
    let now_epoch = 1_700_000_000u64;
    let stamped = HttpDate::from(UNIX_EPOCH + Duration::from_secs(now_epoch + 90)).render();
    let later = response(503, &[("retry-after", stamped.as_str())]);
    let now = fixed_now(now_epoch);
    assert_eq!(retry_after(&later, &*now), Some(Duration::from_secs(90)));
}

#[test]
fn a_retry_after_date_is_the_delay_it_names() {
    let epoch = 1_445_428_800u64; // Wed, 21 Oct 2015 12:00:00 GMT
    let spelled = HttpDate::from(UNIX_EPOCH + Duration::from_secs(epoch)).render();
    assert_eq!(
        spelled.as_str().parse::<HttpDate>().map(HttpDate::at),
        Ok(UNIX_EPOCH + Duration::from_secs(epoch))
    );
}

/// A header the grammar refuses is no information, not a delay: a malformed
/// `Retry-After` used to be parsed field by field, so `31 Feb` and a trailing
/// word both became *some* instant and the retry waited for it.
#[test]
fn a_malformed_retry_after_date_asks_for_no_delay() {
    let now = fixed_now(1_700_000_000);
    for header in [
        "Sun, 31 Feb 1994 08:49:37 GMT",
        "Sun, 06 Nov 1994 25:49:37 GMT",
        "Sun, 06 Nov 1994 08:49:37 GMT plus",
    ] {
        let refused = response(503, &[("retry-after", header)]);
        assert_eq!(retry_after(&refused, &*now), None, "`{header}`");
    }
}
