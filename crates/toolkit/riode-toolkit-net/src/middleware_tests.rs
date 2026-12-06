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

/// Renders an epoch as an IMF-fixdate, the inverse of `parse_http_date`.
fn http_date(epoch: u64) -> String {
    const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let days = (epoch / 86_400) as i64;
    let rem = epoch % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{}, {:02} {} {} {:02}:{:02}:{:02} GMT",
        WEEKDAYS[(days.rem_euclid(7) + 4) as usize % 7],
        d, MONTHS[(m - 1) as usize], y, rem / 3_600, rem % 3_600 / 60, rem % 60
    )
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
        self.script.lock().unwrap().pop_front().expect("script exhausted")
    }
}

#[test]
fn non_2xx_with_no_retry_is_a_value() {
    let transport = ScriptTransport::new(vec![Ok(response(404, &[]))]);
    let policy = RetryPolicy::new();
    let result = exchange_with_retry(&policy, &transport, &request(), &Cancel::never(), Limits::default());
    let response = result.expect("404 with Retry::None is a value, not an error");
    assert_eq!(response.status, 404);
    assert_eq!(transport.calls.load(Ordering::SeqCst), 1, "no retry was run");
}

#[test]
fn second_retry_demand_yields_retries_exhausted() {
    let transport = ScriptTransport::new(vec![
        Ok(response(503, &[("retry-after", "1")])),
        Ok(response(503, &[("retry-after", "1")])),
    ]);
    let waits = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&waits);
    let policy = RetryPolicy::new()
        .with_wait(Arc::new(move |_| { counter.fetch_add(1, Ordering::SeqCst); }));
    let error = exchange_with_retry(&policy, &transport, &request(), &Cancel::never(), Limits::default())
        .expect_err("a second Retry::After demand is exhaustion");
    assert!(matches!(error, MiddlewareError::Exhausted { demanded: 2 }));
    assert_eq!(waits.load(Ordering::SeqCst), 1, "exactly one retry ran before giving up");
}

#[test]
fn one_retry_then_success_is_ok() {
    let transport = ScriptTransport::new(vec![
        Ok(response(503, &[])),
        Ok(response(200, &[])),
    ]);
    let policy = RetryPolicy::new().with_wait(Arc::new(|_| {}));
    let response = exchange_with_retry(&policy, &transport, &request(), &Cancel::never(), Limits::default())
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
    let stamped = http_date(now_epoch + 90);
    let later = response(503, &[("retry-after", stamped.as_str())]);
    let now = fixed_now(now_epoch);
    assert_eq!(retry_after(&later, &*now), Some(Duration::from_secs(90)));
}

#[test]
fn date_parsed_is_inverse_of_rendered() {
    let epoch = 1_445_428_800u64; // Wed, 21 Oct 2015 12:00:00 GMT
    assert_eq!(
        parse_http_date(&http_date(epoch)),
        Some(UNIX_EPOCH + Duration::from_secs(epoch))
    );
}
