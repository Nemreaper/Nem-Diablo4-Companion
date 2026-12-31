//! Production single-hop `ureq` + `rustls` HTTPS transport for Maxroll Diablo IV imports.
//!
//! Lives strictly inside `nem-diablo4-window` so `nem-diablo4-core` remains HTTP-free.
//! Configured with `max_redirects(0)` so `nem-diablo4-core::maxroll::import_maxroll_d4_url_with`
//! owns the `0..=5` manual redirect loop and per-hop host allowlist enforcement.

use std::io::Read;
use std::sync::Arc;
use std::time::{Duration, Instant};

use nem_diablo4_core::{
    MaxrollError, MaxrollHttpResponse, MaxrollTransport, validate_maxroll_fetch_url,
};

pub const MAXROLL_USER_AGENT: &str = concat!(
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Nem-Diablo4-Companion/",
    env!("CARGO_PKG_VERSION")
);

const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const PER_READ_TIMEOUT: Duration = Duration::from_secs(4);

/// Builds the single-hop `ureq` HTTPS agent with explicit `rustls::crypto::ring`
/// provider, WebPKI root certificates, and `max_redirects(0)`.
pub fn build_maxroll_http_agent() -> ureq::Agent {
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls_cfg = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .root_certs(ureq::tls::RootCerts::WebPki)
        .unversioned_rustls_crypto_provider(provider)
        .build();
    ureq::Agent::new_with_config(
        ureq::config::Config::builder()
            .tls_config(tls_cfg)
            .timeout_global(Some(REQUEST_TIMEOUT))
            .timeout_recv_body(Some(PER_READ_TIMEOUT))
            .max_redirects(0)
            .http_status_as_error(false)
            .build(),
    )
}

/// Production single-hop HTTPS transport (`max_redirects(0)`, streaming cap `max_bytes`).
#[derive(Debug, Default, Clone, Copy)]
pub struct UreqMaxrollTransport;

impl MaxrollTransport for UreqMaxrollTransport {
    fn fetch_https(
        &self,
        url: &str,
        max_bytes: usize,
    ) -> Result<MaxrollHttpResponse, MaxrollError> {
        let validated = validate_maxroll_fetch_url(url)?;
        let agent = build_maxroll_http_agent();
        let deadline = Instant::now() + REQUEST_TIMEOUT;

        let resp = agent
            .get(validated.as_str())
            .header("User-Agent", MAXROLL_USER_AGENT)
            .header("Accept", "application/json, text/html;q=0.9, */*;q=0.1")
            .call()
            .map_err(|e| MaxrollError::Network(e.to_string()))?;

        let status = resp.status().as_u16();
        let location = resp
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let cache_control = resp
            .headers()
            .get("cache-control")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);

        // Redirects carry no required payload; only read bounded body on non-redirect responses.
        let body = if matches!(status, 301 | 302 | 303 | 307 | 308) {
            Vec::new()
        } else {
            let mut reader = resp.into_body().into_reader();
            read_bounded_bytes(&mut reader, max_bytes, deadline)?
        };

        Ok(MaxrollHttpResponse {
            status,
            location,
            cache_control,
            body,
        })
    }
}

pub fn read_bounded_bytes<R: Read>(
    reader: &mut R,
    max_bytes: usize,
    deadline: Instant,
) -> Result<Vec<u8>, MaxrollError> {
    let mut out = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        if Instant::now() > deadline {
            return Err(MaxrollError::Network("request timed out".to_string()));
        }
        let n = reader
            .read(&mut buf)
            .map_err(|e| MaxrollError::Network(e.to_string()))?;
        if n == 0 {
            break;
        }
        if out.len().saturating_add(n) > max_bytes {
            return Err(MaxrollError::PayloadTooLarge { max: max_bytes });
        }
        out.extend_from_slice(&buf[..n]);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn read_bounded_bytes_accepts_exact_limit_and_rejects_overflow_without_unbounded_read() {
        let deadline = Instant::now() + Duration::from_secs(10);

        let exact = vec![b'x'; 1024];
        let mut cursor = Cursor::new(exact.clone());
        let got = read_bounded_bytes(&mut cursor, 1024, deadline).expect("exact limit ok");
        assert_eq!(got, exact);

        // Infinite reader must stop immediately once > max_bytes is read
        let mut infinite = std::io::repeat(b'a');
        let err = read_bounded_bytes(&mut infinite, 2048, deadline)
            .expect_err("overflow must fail with PayloadTooLarge");
        assert!(matches!(err, MaxrollError::PayloadTooLarge { max: 2048 }));
    }

    #[test]
    fn transport_rejects_disallowed_urls_before_network_io_and_builds_agent() {
        let _agent = build_maxroll_http_agent();
        let transport = UreqMaxrollTransport;
        let err = transport
            .fetch_https("http://maxroll.gg/d4/planner/pp1us908", 1024)
            .expect_err("non-HTTPS must fail before network");
        assert!(matches!(err, MaxrollError::DisallowedHost(_)));

        let err_evil = transport
            .fetch_https("https://evil.example/d4/planner/pp1us908", 1024)
            .expect_err("disallowed host must fail before network");
        assert!(matches!(err_evil, MaxrollError::DisallowedHost(_)));
    }
}
