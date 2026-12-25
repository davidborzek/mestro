//! The one blocking HTTP agent behind the cover fetch and the MA
//! REST calls. TLS runs on `ring` (the image has no C crypto build)
//! and, like before the ureq 3 move, nothing is read from the
//! proxy environment variables.

use std::sync::{Arc, LazyLock};
use ureq::tls::{TlsConfig, TlsProvider};
use ureq::Agent;

/// redirects followed per request (the ureq 2 default)
const MAX_REDIRECTS: u32 = 5;

// rustls deprecates its ring provider for lacking post-quantum key
// exchange; the alternative (aws-lc-rs) needs a C build the image avoids
#[expect(deprecated, reason = "ring provider: the image builds no C crypto")]
static AGENT: LazyLock<Agent> = LazyLock::new(|| {
    let crypto = Arc::new(rustls::crypto::ring::default_provider());
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(crypto)
        .build();
    Agent::config_builder()
        .tls_config(tls)
        .proxy(None)
        .max_redirects(MAX_REDIRECTS)
        .build()
        .new_agent()
});

pub fn agent() -> &'static Agent {
    &AGENT
}
