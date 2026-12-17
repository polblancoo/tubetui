//! One place to build the HTTP agents, so every request trusts the same CAs.

use ureq::config::ConfigBuilder;
use ureq::typestate::AgentScope;
use ureq::tls::{RootCerts, TlsConfig};

/// An agent config that trusts the operating system's certificate store (like yt-dlp and mpv do),
/// so networks with a TLS-inspecting proxy (a company CA) work.
pub fn config() -> ConfigBuilder<AgentScope> {
    ureq::Agent::config_builder().tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
}
