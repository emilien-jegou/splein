# riode-toolkit-net

Blocking HTTP client and connectivity hooks for riode

The transport half of the data toolkit: `riode-toolkit-query` knows nothing
about sockets, and this crate knows nothing about caching.

- [`Http`]: the runtime's client — base URL, default headers, limits, and a
request-rewriting middleware chain.
- [`Request`]: the builder. Path and query parameters are percent-encoded by
construction; `send()` blocks, because the caller is always a backend
thread in this family.
- [`Response`]: a non-2xx status is *not* an error unless the caller asks
with `error_for_status()`.
- [`Transport`]: where a request goes. `TcpTransport` speaks HTTP/1.1 over
`std::net`; it links no TLS stack, so `https` reports the transport it needs
rather than failing obscurely. `UreqBackend` (feature `ureq`) is that transport,
rustls included.
- [`use_online`]: connectivity as a signal, for `refetch_on_reconnect`.

Deferred: `on_status` retry hooks, multipart bodies, cookie jars, compression
and HTTP/2 — each is listed in `docs/research/desired-more-toolkit-api.md` §3.9.

```rust,no_run
# use std::cell::RefCell;
# use std::rc::Rc;
# use riode_core::reactive::hooks::Cx;
# use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_common::Cancel;
use riode_toolkit_net::{use_http_client, NetError};
# let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
# let _ambient = ambient_guard(&runtime);
# let cx = Cx::new(Rc::clone(&runtime));
# use std::time::Duration;
# #[derive(serde::Deserialize)]
# struct Health { ok: bool }
# cx.enter_keyed("shell", || {
let http = use_http_client()
.base_url(Url::parse("https://api.example.com").expect("a literal url"))
.header("accept", "application/json")
.timeout(Duration::from_secs(10))
.call();

// One call site, blocking, cancellable: a non-2xx is a value here, not a panic.
let response = http.get("/status").send(&Cancel::never())?;
response.status();                       // 200
response.error_for_status()?.json::<Health>()?;
# Ok::<(), NetError>(())
# }).expect("the snippet compiles");
```

Part of the riode toolkit family; see the documentation site's Libraries section for usage.
