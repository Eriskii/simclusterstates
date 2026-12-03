use std::collections::{BTreeMap, HashMap};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::Utc;
use p256::SecretKey;
use p256::ecdsa::{Signature, SigningKey, signature::Signer};
use p256::elliptic_curve::sec1::ToEncodedPoint;
use rand::RngCore;
use rand::rngs::OsRng;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use url::Url;
use uuid::Uuid;

use crate::config::Config;
use crate::db::{Db, NationRecord, OAuthClientKey, PendingOAuthState, Session};
use crate::game::flags::FlagSpec;

const OAUTH_STATE_TTL_SECS: i64 = 600;
const CLIENT_ASSERTION_TYPE_JWT_BEARER: &str =
    "urn:ietf:params:oauth:client-assertion-type:jwt-bearer";

#[derive(Debug, Error)]
pub enum OAuthError {
    #[error("Invalid identifier or handle: {0}")]
    InvalidInput(String),
    #[error("Identity resolution failed: {0}")]
    Resolution(String),
    #[error("OAuth metadata discovery failed: {0}")]
    Discovery(String),
    #[error("OAuth protocol error: {0}")]
    Protocol(String),
    #[error("PDS XRPC error: {0}")]
    Xrpc(String),
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Database error: {0}")]
    Db(#[from] rusqlite::Error),
}

#[derive(Debug, Clone)]
pub struct ResolvedIdentity {
    pub did: String,
    pub handle: String,
    pub pds_url: String,
}

#[derive(Debug, Deserialize)]
struct ProtectedResourceMeta {
    resource: Option<String>,
    authorization_servers: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct AuthServerMeta {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    pushed_authorization_request_endpoint: Option<String>,
    client_id_metadata_document_supported: Option<bool>,
    dpop_signing_alg_values_supported: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct ParResponse {
    request_uri: String,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    sub: String,
    token_type: Option<String>,
    scope: Option<String>,
    expires_in: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordWriteResult {
    pub uri: String,
    pub cid: String,
}

#[derive(Clone)]
pub struct AtprotoOAuthClient {
    http: Client,
    config: Config,
    refresh_locks: Arc<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>>,
}

fn is_public_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    if ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_multicast()
        || ip.is_unspecified()
    {
        return false;
    }
    // 0.0.0.0/8 ("this network")
    if o[0] == 0 {
        return false;
    }
    // 100.64.0.0/10 (RFC 6598 Shared Address Space / CGNAT)
    if o[0] == 100 && (64..=127).contains(&o[1]) {
        return false;
    }
    // 192.0.0.0/24 (IETF protocol assignments)
    if o[0] == 192 && o[1] == 0 && o[2] == 0 {
        return false;
    }
    // 198.18.0.0/15 (benchmarking)
    if o[0] == 198 && (18..=19).contains(&o[1]) {
        return false;
    }
    // 240.0.0.0/4 (reserved)
    if o[0] >= 240 {
        return false;
    }
    true
}

fn is_public_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_public_ipv4(v4);
    }
    if ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() {
        return false;
    }
    let segs = ip.segments();
    // Unique local fc00::/7
    if (segs[0] & 0xfe00) == 0xfc00 {
        return false;
    }
    // Link-local unicast fe80::/10
    if (segs[0] & 0xffc0) == 0xfe80 {
        return false;
    }
    // Documentation 2001:db8::/32
    if segs[0] == 0x2001 && segs[1] == 0x0db8 {
        return false;
    }
    // Site-local deprecated fec0::/10
    if (segs[0] & 0xffc0) == 0xfec0 {
        return false;
    }
    true
}

pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_ipv4(v4),
        IpAddr::V6(v6) => is_public_ipv6(v6),
    }
}

/// Strictly validate that a remote OAuth / PDS / DID URL is a public `https://` endpoint
/// (blocks SSRF against loopback, link-local cloud metadata, RFC1918, and non-HTTPS schemes).
pub fn validate_public_https_url_syntax(raw: &str) -> Result<Url, OAuthError> {
    let parsed = Url::parse(raw.trim())
        .map_err(|e| OAuthError::InvalidInput(format!("invalid URL '{raw}': {e}")))?;

    if parsed.scheme() != "https" {
        return Err(OAuthError::Protocol(format!(
            "remote ATProto endpoint must use https:// (got '{}')",
            parsed.scheme()
        )));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(OAuthError::Protocol(
            "remote URL must not embed credentials".into(),
        ));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| OAuthError::Protocol("remote URL is missing a host".into()))?;
    let host_lc = host.trim_end_matches('.').to_lowercase();
    if host_lc.is_empty()
        || host_lc == "localhost"
        || host_lc.ends_with(".localhost")
        || host_lc.ends_with(".local")
        || host_lc.ends_with(".internal")
        || host_lc.ends_with(".home.arpa")
    {
        return Err(OAuthError::Protocol(format!(
            "disallowed local/internal host '{host}'"
        )));
    }
    // Reject raw IP addresses (both IPv4 and IPv6 literals) that are non-public
    let stripped = host_lc.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = stripped.parse::<IpAddr>() {
        if !is_public_ip(ip) {
            return Err(OAuthError::Protocol(format!(
                "disallowed non-public IP endpoint '{ip}'"
            )));
        }
    }
    Ok(parsed)
}

/// Validate URL syntax AND resolve DNS to ensure every target IP is globally routable (anti-SSRF).
pub async fn validate_public_https_url(raw: &str) -> Result<Url, OAuthError> {
    let parsed = validate_public_https_url_syntax(raw)?;
    let host = parsed
        .host_str()
        .ok_or_else(|| OAuthError::Protocol("missing host".into()))?;
    let port = parsed.port_or_known_default().unwrap_or(443);

    let addrs = tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| OAuthError::Discovery(format!("DNS resolution failed for '{host}': {e}")))?;

    let mut resolved_any = false;
    for sock in addrs {
        resolved_any = true;
        if !is_public_ip(sock.ip()) {
            return Err(OAuthError::Protocol(format!(
                "endpoint '{host}' resolved to non-public IP {}",
                sock.ip()
            )));
        }
    }
    if !resolved_any {
        return Err(OAuthError::Discovery(format!(
            "no DNS records found for '{host}'"
        )));
    }
    Ok(parsed)
}

pub fn validate_handle(raw_handle: &str) -> Result<String, OAuthError> {
    let handle = raw_handle.trim().trim_start_matches('@').to_lowercase();
    if handle.is_empty() || handle.len() > 253 || !handle.contains('.') {
        return Err(OAuthError::InvalidInput(format!(
            "'{raw_handle}' does not look like an ATProto handle, DID, or PDS URL"
        )));
    }
    if handle.parse::<IpAddr>().is_ok() {
        return Err(OAuthError::InvalidInput(format!(
            "'{raw_handle}' cannot be an IP address"
        )));
    }
    let labels: Vec<&str> = handle.split('.').collect();
    if labels.len() < 2 {
        return Err(OAuthError::InvalidInput(format!(
            "invalid handle '{raw_handle}'"
        )));
    }
    for label in &labels {
        if label.is_empty()
            || label.len() > 63
            || label.starts_with('-')
            || label.ends_with('-')
            || !label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(OAuthError::InvalidInput(format!(
                "invalid handle syntax '{raw_handle}'"
            )));
        }
    }
    let tld = labels.last().copied().unwrap_or("");
    if matches!(tld, "localhost" | "local" | "internal" | "arpa")
        || tld.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(OAuthError::InvalidInput(format!(
            "disallowed handle TLD in '{raw_handle}'"
        )));
    }
    Ok(handle)
}

pub fn validate_did(raw_did: &str) -> Result<String, OAuthError> {
    let did = raw_did.trim();
    if let Some(rest) = did.strip_prefix("did:plc:") {
        if rest.len() == 24
            && rest
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'2'..=b'7'))
        {
            return Ok(did.to_string());
        }
        return Err(OAuthError::InvalidInput(format!(
            "malformed did:plc identifier '{did}'"
        )));
    }
    if let Some(rest) = did.strip_prefix("did:web:") {
        if rest.is_empty() || rest.contains('/') || rest.contains('?') || rest.contains('#') {
            return Err(OAuthError::InvalidInput(format!(
                "malformed did:web identifier '{did}'"
            )));
        }
        // ATProto did:web only allows bare hostnames (no path segments)
        if rest.contains(':') {
            return Err(OAuthError::InvalidInput(format!(
                "ATProto did:web does not allow ports or paths: '{did}'"
            )));
        }
        let _ = validate_handle(rest)?;
        return Ok(did.to_string());
    }
    Err(OAuthError::InvalidInput(format!(
        "unsupported DID method: '{did}'"
    )))
}

fn ec_public_coords(sk: &SecretKey) -> Result<(String, String), OAuthError> {
    let pk = sk.public_key();
    let point = pk.to_encoded_point(false);
    let x = point
        .x()
        .ok_or_else(|| OAuthError::Protocol("missing EC x coordinate".into()))?;
    let y = point
        .y()
        .ok_or_else(|| OAuthError::Protocol("missing EC y coordinate".into()))?;
    Ok((URL_SAFE_NO_PAD.encode(x), URL_SAFE_NO_PAD.encode(y)))
}

/// Compute RFC 7638 JWK SHA-256 thumbprint (`jkt`) for a P-256 key.
pub fn jwk_thumbprint(sk: &SecretKey) -> Result<String, OAuthError> {
    let (x, y) = ec_public_coords(sk)?;
    // Canonical RFC 7638 member order: crv, kty, x, y (strictly lexicographical, no whitespace)
    let canonical = format!(r#"{{"crv":"P-256","kty":"EC","x":"{x}","y":"{y}"}}"#);
    let digest = Sha256::digest(canonical.as_bytes());
    Ok(URL_SAFE_NO_PAD.encode(digest))
}

pub fn public_jwk_from_private(jwk_private: &str, kid: &str) -> Result<serde_json::Value, OAuthError> {
    let sk = SecretKey::from_jwk_str(jwk_private)
        .map_err(|e| OAuthError::Protocol(format!("invalid client JWK: {e}")))?;
    let (x, y) = ec_public_coords(&sk)?;
    Ok(serde_json::json!({
        "kty": "EC",
        "crv": "P-256",
        "x": x,
        "y": y,
        "kid": kid,
        "use": "sig",
        "alg": "ES256"
    }))
}

fn header_contains_dpop_nonce_error(resp: &reqwest::Response) -> bool {
    resp.headers()
        .get("www-authenticate")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_ascii_lowercase().contains("use_dpop_nonce"))
        .unwrap_or(false)
}

impl AtprotoOAuthClient {
    pub fn new(config: Config) -> Self {
        let http = Client::builder()
            .user_agent("simclusterstates/0.2 (+https://github.com/Eriskii/simclusterstates)")
            .timeout(Duration::from_secs(15))
            .connect_timeout(Duration::from_secs(5))
            // Disable redirects on OAuth/discovery fetches to prevent SSRF redirect bypasses
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("reqwest client build");
        Self {
            http,
            config,
            refresh_locks: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn generate_dpop_jwk() -> String {
        let sk = SecretKey::random(&mut OsRng);
        sk.to_jwk_string().to_string()
    }

    pub fn generate_random_token(bytes: usize) -> String {
        let mut buf = vec![0u8; bytes];
        OsRng.fill_bytes(&mut buf);
        URL_SAFE_NO_PAD.encode(buf)
    }

    pub fn pkce_s256(verifier: &str) -> String {
        let digest = Sha256::digest(verifier.as_bytes());
        URL_SAFE_NO_PAD.encode(digest)
    }

    /// Ensure a persistent ES256 confidential client signing key exists in SQLite
    /// (or load an explicit `OAUTH_CLIENT_JWK` env override if provided).
    pub fn ensure_client_signing_key(&self, db: &Db) -> Result<OAuthClientKey, OAuthError> {
        if let Ok(env_jwk) = std::env::var("OAUTH_CLIENT_JWK") {
            let trimmed = env_jwk.trim();
            if !trimmed.is_empty() {
                let sk = SecretKey::from_jwk_str(trimmed)
                    .map_err(|e| OAuthError::Protocol(format!("invalid OAUTH_CLIENT_JWK: {e}")))?;
                let kid = jwk_thumbprint(&sk)?;
                let key = OAuthClientKey {
                    kid,
                    jwk_private: trimmed.to_string(),
                    active: true,
                    created_at: Utc::now().timestamp(),
                };
                db.insert_oauth_client_key(&key)?;
                return Ok(key);
            }
        }

        if let Some(existing) = db.get_active_oauth_client_key()? {
            return Ok(existing);
        }

        let sk = SecretKey::random(&mut OsRng);
        let kid = jwk_thumbprint(&sk)?;
        let key = OAuthClientKey {
            kid,
            jwk_private: sk.to_jwk_string().to_string(),
            active: true,
            created_at: Utc::now().timestamp(),
        };
        db.insert_oauth_client_key(&key)?;
        Ok(key)
    }

    /// Build the public JWKS document served at `/oauth/jwks.json`.
    pub fn jwks_json(&self, db: &Db) -> Result<serde_json::Value, OAuthError> {
        let _ = self.ensure_client_signing_key(db)?;
        let stored = db.list_oauth_client_keys()?;
        let mut keys = Vec::with_capacity(stored.len());
        for k in stored {
            keys.push(public_jwk_from_private(&k.jwk_private, &k.kid)?);
        }
        Ok(serde_json::json!({ "keys": keys }))
    }

    /// Resolve the client signing key bound to a session/state (or fall back to the active key).
    fn resolve_client_signing_key(
        &self,
        db: &Db,
        bound_kid: Option<&str>,
    ) -> Result<OAuthClientKey, OAuthError> {
        if let Some(kid) = bound_kid {
            if let Some(key) = db.get_oauth_client_key(kid)? {
                return Ok(key);
            }
        }
        self.ensure_client_signing_key(db)
    }

    /// Generate a fresh RFC 7523 ES256 `client_assertion` JWT for confidential client authentication.
    /// Must be freshly generated on every HTTP request (including DPoP nonce retries) so `jti` is unique.
    pub fn make_client_assertion(
        &self,
        key: &OAuthClientKey,
        issuer: &str,
    ) -> Result<String, OAuthError> {
        let sk = SecretKey::from_jwk_str(&key.jwk_private)
            .map_err(|e| OAuthError::Protocol(format!("invalid client signing key: {e}")))?;
        let client_id = self.config.client_id();
        let now = Utc::now().timestamp();

        let header = serde_json::json!({
            "alg": "ES256",
            "kid": key.kid,
            "typ": "JWT",
        });
        let payload = serde_json::json!({
            "iss": client_id,
            "sub": client_id,
            "aud": issuer,
            "jti": Uuid::new_v4().to_string(),
            "iat": now,
            "exp": now + 60,
        });

        let header_b64 = URL_SAFE_NO_PAD.encode(header.to_string().as_bytes());
        let payload_b64 = URL_SAFE_NO_PAD.encode(payload.to_string().as_bytes());
        let signing_input = format!("{header_b64}.{payload_b64}");

        let signing_key = SigningKey::from(&sk);
        let sig: Signature = signing_key.sign(signing_input.as_bytes());
        let sig_b64 = URL_SAFE_NO_PAD.encode(sig.to_bytes());
        Ok(format!("{signing_input}.{sig_b64}"))
    }

    /// Generate an ES256 DPoP proof JWT (RFC 9449 + ATProto OAuth profile).
    pub fn make_dpop_proof(
        dpop_jwk: &str,
        method: &str,
        target_url: &str,
        nonce: Option<&str>,
        access_token: Option<&str>,
    ) -> Result<String, OAuthError> {
        let sk = SecretKey::from_jwk_str(dpop_jwk)
            .map_err(|e| OAuthError::Protocol(format!("invalid DPoP key: {e}")))?;
        let (x, y) = ec_public_coords(&sk)?;

        // RFC 9449 §4.2: htu is the HTTP URI without query and fragment parts
        let mut parsed =
            Url::parse(target_url).map_err(|e| OAuthError::Protocol(format!("bad htu: {e}")))?;
        parsed.set_query(None);
        parsed.set_fragment(None);
        let htu = parsed.to_string();

        let header = serde_json::json!({
            "typ": "dpop+jwt",
            "alg": "ES256",
            "jwk": {
                "kty": "EC",
                "crv": "P-256",
                "x": x,
                "y": y,
            }
        });

        let mut payload = serde_json::json!({
            "jti": Uuid::new_v4().to_string(),
            "htm": method.to_uppercase(),
            "htu": htu,
            "iat": Utc::now().timestamp(),
        });

        if let Some(n) = nonce.filter(|s| !s.is_empty()) {
            payload["nonce"] = serde_json::Value::String(n.to_string());
        }
        if let Some(tok) = access_token {
            let ath = URL_SAFE_NO_PAD.encode(Sha256::digest(tok.as_bytes()));
            payload["ath"] = serde_json::Value::String(ath);
        }

        let header_b64 = URL_SAFE_NO_PAD.encode(header.to_string().as_bytes());
        let payload_b64 = URL_SAFE_NO_PAD.encode(payload.to_string().as_bytes());
        let signing_input = format!("{header_b64}.{payload_b64}");

        let signing_key = SigningKey::from(&sk);
        let sig: Signature = signing_key.sign(signing_input.as_bytes());
        let sig_b64 = URL_SAFE_NO_PAD.encode(sig.to_bytes());

        Ok(format!("{signing_input}.{sig_b64}"))
    }

    fn session_refresh_lock(&self, session_id: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut guard = self.refresh_locks.lock().unwrap();
        if guard.len() > 2048 {
            guard.retain(|_, v| Arc::strong_count(v) > 1);
        }
        guard
            .entry(session_id.to_string())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }

    /// Resolve a handle (e.g. `eriskii.net` or `alice.bsky.social`) to a DID.
    pub async fn resolve_handle(&self, raw_handle: &str) -> Result<String, OAuthError> {
        let handle = validate_handle(raw_handle)?;

        // 1. Try HTTPS well-known atproto-did (SSRF-validated)
        let wk_url = format!("https://{handle}/.well-known/atproto-did");
        if validate_public_https_url(&wk_url).await.is_ok() {
            if let Ok(resp) = self.http.get(&wk_url).send().await {
                if resp.status().is_success() {
                    if let Ok(txt) = resp.text().await {
                        let trimmed = txt.trim();
                        if let Ok(valid) = validate_did(trimmed) {
                            return Ok(valid);
                        }
                    }
                }
            }
        }

        // 2. Fall back to Bluesky public AppView resolveHandle
        let api_url = format!(
            "https://public.api.bsky.app/xrpc/com.atproto.identity.resolveHandle?handle={}",
            urlencoding::encode(&handle)
        );
        let resp = self.http.get(&api_url).send().await?;
        if !resp.status().is_success() {
            return Err(OAuthError::Resolution(format!(
                "could not resolve handle '@{handle}' (HTTP {})",
                resp.status()
            )));
        }
        let body: serde_json::Value = resp.json().await?;
        let raw_did = body
            .get("did")
            .and_then(|v| v.as_str())
            .ok_or_else(|| OAuthError::Resolution(format!("no DID returned for '@{handle}'")))?;
        validate_did(raw_did)
    }

    /// Resolve a DID (`did:plc:...` or `did:web:...`) to its SSRF-validated PDS URL and canonical handle.
    pub async fn resolve_did(&self, raw_did: &str) -> Result<ResolvedIdentity, OAuthError> {
        let did = validate_did(raw_did)?;
        let doc_url = if did.starts_with("did:plc:") {
            format!("https://plc.directory/{did}")
        } else if let Some(domain) = did.strip_prefix("did:web:") {
            let url = format!("https://{domain}/.well-known/did.json");
            validate_public_https_url(&url).await?;
            url
        } else {
            return Err(OAuthError::Resolution(format!(
                "unsupported DID method: {did}"
            )));
        };

        let resp = self.http.get(&doc_url).send().await?;
        if !resp.status().is_success() {
            return Err(OAuthError::Resolution(format!(
                "DID document lookup failed for {did} (HTTP {})",
                resp.status()
            )));
        }
        let doc: serde_json::Value = resp.json().await?;

        let raw_pds_url = doc
            .get("service")
            .and_then(|s| s.as_array())
            .and_then(|arr| {
                arr.iter().find(|svc| {
                    svc.get("id").and_then(|v| v.as_str()) == Some("#atproto_pds")
                        || svc.get("type").and_then(|v| v.as_str())
                            == Some("AtprotoPersonalDataServer")
                })
            })
            .and_then(|svc| svc.get("serviceEndpoint").and_then(|v| v.as_str()))
            .map(|s| s.trim_end_matches('/').to_string())
            .ok_or_else(|| OAuthError::Resolution(format!("no #atproto_pds in DID doc for {did}")))?;

        let pds_parsed = validate_public_https_url(&raw_pds_url).await?;
        let pds_url = pds_parsed.origin().ascii_serialization();

        let handle = doc
            .get("alsoKnownAs")
            .and_then(|v| v.as_array())
            .and_then(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str())
                    .find_map(|s| s.strip_prefix("at://"))
            })
            .unwrap_or(&did)
            .to_string();

        Ok(ResolvedIdentity {
            did,
            handle,
            pds_url,
        })
    }

    async fn discover_auth_server(
        &self,
        pds_or_as_url: &str,
    ) -> Result<(String, AuthServerMeta), OAuthError> {
        let base_parsed = validate_public_https_url(pds_or_as_url).await?;
        let base = base_parsed.origin().ascii_serialization();

        // First try Protected Resource Metadata (standard for a PDS)
        let pr_url = format!("{base}/.well-known/oauth-protected-resource");
        let auth_server = if let Ok(resp) = self.http.get(&pr_url).send().await {
            if resp.status().is_success() {
                let pr: ProtectedResourceMeta = resp.json().await.map_err(|e| {
                    OAuthError::Discovery(format!("invalid protected resource metadata: {e}"))
                })?;
                if let Some(ref res) = pr.resource {
                    if res.trim_end_matches('/') != base {
                        return Err(OAuthError::Discovery(format!(
                            "protected resource mismatch: expected {base}, got {res}"
                        )));
                    }
                }
                let raw_as = pr
                    .authorization_servers
                    .into_iter()
                    .next()
                    .ok_or_else(|| OAuthError::Discovery("no authorization_servers listed".into()))?;
                let parsed_as = validate_public_https_url(&raw_as).await?;
                parsed_as.origin().ascii_serialization()
            } else {
                base.clone()
            }
        } else {
            base.clone()
        };

        let as_url = format!("{auth_server}/.well-known/oauth-authorization-server");
        let resp = self.http.get(&as_url).send().await?;
        if !resp.status().is_success() {
            return Err(OAuthError::Discovery(format!(
                "could not fetch {as_url} (HTTP {})",
                resp.status()
            )));
        }
        let meta: AuthServerMeta = resp.json().await.map_err(|e| {
            OAuthError::Discovery(format!("invalid authorization server metadata: {e}"))
        })?;

        if meta.issuer.trim_end_matches('/') != auth_server {
            return Err(OAuthError::Discovery(format!(
                "issuer mismatch: expected {auth_server}, got {}",
                meta.issuer
            )));
        }
        if meta.client_id_metadata_document_supported != Some(true) {
            return Err(OAuthError::Discovery(
                "authorization server does not declare client_id_metadata_document_supported=true"
                    .into(),
            ));
        }
        if let Some(ref algs) = meta.dpop_signing_alg_values_supported {
            if !algs.iter().any(|a| a == "ES256") {
                return Err(OAuthError::Discovery(
                    "authorization server does not support ES256 DPoP proofs".into(),
                ));
            }
        }

        // SSRF-validate all discovered OAuth endpoints
        validate_public_https_url(&meta.authorization_endpoint).await?;
        validate_public_https_url(&meta.token_endpoint).await?;
        if let Some(ref par_ep) = meta.pushed_authorization_request_endpoint {
            validate_public_https_url(par_ep).await?;
        }

        Ok((auth_server, meta))
    }

    /// Initiate ATProto PDS OAuth 2.0 login (handle, DID, or PDS URL) using PAR + PKCE + DPoP
    /// (plus ES256 `private_key_jwt` client authentication in public HTTPS mode).
    pub async fn start_login(&self, db: &Db, raw_input: &str) -> Result<String, OAuthError> {
        let input = raw_input.trim();
        if input.is_empty() {
            return Err(OAuthError::InvalidInput(
                "Please enter your Bluesky/ATProto handle, DID, or PDS URL.".into(),
            ));
        }

        let (did, handle, pds_url, login_hint) = if input.starts_with("https://")
            || input.starts_with("http://")
        {
            let parsed = validate_public_https_url(input).await?;
            let origin = parsed.origin().ascii_serialization();
            (None, None, origin, None)
        } else if input.starts_with("did:") {
            let id = self.resolve_did(input).await?;
            (
                Some(id.did),
                Some(id.handle.clone()),
                id.pds_url,
                Some(id.handle),
            )
        } else {
            let resolved_did = self.resolve_handle(input).await?;
            let id = self.resolve_did(&resolved_did).await?;
            (
                Some(id.did),
                Some(id.handle.clone()),
                id.pds_url,
                Some(id.handle),
            )
        };

        let (auth_server, meta) = self.discover_auth_server(&pds_url).await?;
        let par_endpoint = meta.pushed_authorization_request_endpoint.ok_or_else(|| {
            OAuthError::Discovery("authorization server missing PAR endpoint".into())
        })?;

        let client_key = if self.config.is_confidential() {
            Some(self.ensure_client_signing_key(db)?)
        } else {
            None
        };

        let dpop_jwk = Self::generate_dpop_jwk();
        let pkce_verifier = Self::generate_random_token(32);
        let code_challenge = Self::pkce_s256(&pkce_verifier);
        let state = Self::generate_random_token(24);
        let client_id = self.config.client_id();
        let redirect_uri = self.config.redirect_uri();
        let scope = self.config.oauth_scope();

        let mut base_form: Vec<(&str, String)> = vec![
            ("response_type", "code".to_string()),
            ("client_id", client_id.clone()),
            ("redirect_uri", redirect_uri),
            ("scope", scope.to_string()),
            ("state", state.clone()),
            ("code_challenge", code_challenge),
            ("code_challenge_method", "S256".to_string()),
        ];
        if let Some(hint) = login_hint {
            base_form.push(("login_hint", hint));
        }

        // Execute PAR with automatic DPoP nonce retry and fresh client_assertion jti per attempt
        let mut nonce: Option<String> = None;
        let mut par_resp_opt: Option<ParResponse> = None;
        for attempt in 0..2 {
            let dpop = Self::make_dpop_proof(
                &dpop_jwk,
                "POST",
                &par_endpoint,
                nonce.as_deref(),
                None,
            )?;
            let mut form = base_form.clone();
            if let Some(ref key) = client_key {
                let assertion = self.make_client_assertion(key, &meta.issuer)?;
                form.push((
                    "client_assertion_type",
                    CLIENT_ASSERTION_TYPE_JWT_BEARER.to_string(),
                ));
                form.push(("client_assertion", assertion));
            }
            let resp = self
                .http
                .post(&par_endpoint)
                .header("DPoP", dpop)
                .form(&form)
                .send()
                .await?;

            if let Some(hdr) = resp.headers().get("dpop-nonce").and_then(|v| v.to_str().ok()) {
                nonce = Some(hdr.to_string());
            }

            if resp.status().is_success() {
                par_resp_opt = Some(resp.json::<ParResponse>().await.map_err(|e| {
                    OAuthError::Protocol(format!("invalid PAR JSON response: {e}"))
                })?);
                break;
            }

            let status = resp.status();
            let header_nonce_err = header_contains_dpop_nonce_error(&resp);
            let err_text = resp.text().await.unwrap_or_default();
            if attempt == 0
                && (header_nonce_err || err_text.contains("use_dpop_nonce"))
                && nonce.is_some()
            {
                continue;
            }
            return Err(OAuthError::Protocol(format!(
                "PAR request failed ({status}): {err_text}"
            )));
        }

        let par = par_resp_opt
            .ok_or_else(|| OAuthError::Protocol("PAR failed after DPoP nonce retry".into()))?;
        if par.request_uri.trim().is_empty() {
            return Err(OAuthError::Protocol("PAR returned empty request_uri".into()));
        }

        db.save_oauth_state(&PendingOAuthState {
            state,
            pkce_verifier,
            dpop_jwk,
            did,
            handle,
            pds_url,
            auth_server,
            token_endpoint: meta.token_endpoint,
            issuer: meta.issuer,
            dpop_nonce: nonce,
            client_key_kid: client_key.as_ref().map(|k| k.kid.clone()),
            created_at: Utc::now().timestamp(),
        })?;

        let mut auth_url = Url::parse(&meta.authorization_endpoint)
            .map_err(|e| OAuthError::Protocol(format!("bad authorization_endpoint: {e}")))?;
        auth_url
            .query_pairs_mut()
            .append_pair("client_id", &client_id)
            .append_pair("request_uri", &par.request_uri);

        Ok(auth_url.to_string())
    }

    /// Complete ATProto OAuth callback, verify TTL, `iss`, `scope`, `token_type`, and DID authority.
    pub async fn complete_callback(
        &self,
        db: &Db,
        state: &str,
        code: &str,
        iss: &str,
    ) -> Result<Session, OAuthError> {
        if state.trim().is_empty() || code.trim().is_empty() || iss.trim().is_empty() {
            return Err(OAuthError::Protocol(
                "Empty OAuth callback parameter (state/code/iss).".into(),
            ));
        }

        let pending = db
            .take_oauth_state(state)?
            .ok_or_else(|| OAuthError::Protocol("Unknown or expired OAuth state.".into()))?;

        let now = Utc::now().timestamp();
        if now - pending.created_at > OAUTH_STATE_TTL_SECS || pending.created_at > now + 60 {
            return Err(OAuthError::Protocol(
                "OAuth login request expired; please start signing in again.".into(),
            ));
        }

        if iss.trim_end_matches('/') != pending.issuer.trim_end_matches('/') {
            return Err(OAuthError::Protocol(format!(
                "Issuer mismatch on callback: expected {}, got {iss}",
                pending.issuer
            )));
        }

        validate_public_https_url(&pending.token_endpoint).await?;

        let client_key = if self.config.is_confidential() {
            Some(self.resolve_client_signing_key(db, pending.client_key_kid.as_deref())?)
        } else {
            None
        };

        let client_id = self.config.client_id();
        let redirect_uri = self.config.redirect_uri();
        let base_form = vec![
            ("grant_type", "authorization_code".to_string()),
            ("code", code.to_string()),
            ("redirect_uri", redirect_uri),
            ("client_id", client_id),
            ("code_verifier", pending.pkce_verifier.clone()),
        ];

        let mut nonce = pending.dpop_nonce.clone();
        let mut token_opt: Option<TokenResponse> = None;
        for attempt in 0..2 {
            let dpop = Self::make_dpop_proof(
                &pending.dpop_jwk,
                "POST",
                &pending.token_endpoint,
                nonce.as_deref(),
                None,
            )?;
            let mut form = base_form.clone();
            if let Some(ref key) = client_key {
                let assertion = self.make_client_assertion(key, &pending.issuer)?;
                form.push((
                    "client_assertion_type",
                    CLIENT_ASSERTION_TYPE_JWT_BEARER.to_string(),
                ));
                form.push(("client_assertion", assertion));
            }
            let resp = self
                .http
                .post(&pending.token_endpoint)
                .header("DPoP", dpop)
                .form(&form)
                .send()
                .await?;

            if let Some(hdr) = resp.headers().get("dpop-nonce").and_then(|v| v.to_str().ok()) {
                nonce = Some(hdr.to_string());
            }

            if resp.status().is_success() {
                token_opt = Some(resp.json::<TokenResponse>().await.map_err(|e| {
                    OAuthError::Protocol(format!("invalid token response JSON: {e}"))
                })?);
                break;
            }

            let status = resp.status();
            let header_nonce_err = header_contains_dpop_nonce_error(&resp);
            let err_text = resp.text().await.unwrap_or_default();
            if attempt == 0
                && (header_nonce_err || err_text.contains("use_dpop_nonce"))
                && nonce.is_some()
            {
                continue;
            }
            return Err(OAuthError::Protocol(format!(
                "Token exchange failed ({status}): {err_text}"
            )));
        }

        let tok = token_opt
            .ok_or_else(|| OAuthError::Protocol("Token exchange failed after retry".into()))?;

        if let Some(ref tt) = tok.token_type {
            if !tt.eq_ignore_ascii_case("dpop") {
                return Err(OAuthError::Protocol(format!(
                    "expected DPoP token_type, got '{tt}'"
                )));
            }
        }
        if let Some(ref scope_str) = tok.scope {
            if !scope_str.split_whitespace().any(|s| s == "atproto") {
                return Err(OAuthError::Protocol(format!(
                    "token response missing required 'atproto' scope (got '{scope_str}')"
                )));
            }
        }
        let validated_sub = validate_did(&tok.sub)?;

        if let Some(ref expected_did) = pending.did {
            if expected_did != &validated_sub {
                return Err(OAuthError::Protocol(format!(
                    "Token sub ({validated_sub}) did not match expected DID ({expected_did})"
                )));
            }
        }

        // Verify the returned `sub` DID's PDS actually authorizes `pending.issuer`
        let identity = self.resolve_did(&validated_sub).await?;
        let (_, verified_as) = self.discover_auth_server(&identity.pds_url).await?;
        if verified_as.issuer.trim_end_matches('/') != pending.issuer.trim_end_matches('/') {
            return Err(OAuthError::Protocol(
                "Authorization server is not authoritative for the returned DID's PDS.".into(),
            ));
        }

        let issued_at = Utc::now().timestamp();
        let expires_at = issued_at + tok.expires_in.unwrap_or(300).clamp(30, 86_400);
        let session = Session {
            session_id: Self::generate_random_token(32),
            did: identity.did,
            handle: identity.handle,
            pds_url: identity.pds_url,
            auth_server: pending.auth_server,
            issuer: pending.issuer,
            token_endpoint: pending.token_endpoint,
            access_token: tok.access_token,
            refresh_token: tok.refresh_token,
            dpop_jwk: pending.dpop_jwk,
            auth_dpop_nonce: nonce,
            pds_dpop_nonce: None,
            client_key_kid: client_key.map(|k| k.kid),
            expires_at,
            created_at: issued_at,
        };
        db.save_session(&session)?;
        Ok(session)
    }

    async fn ensure_fresh_session(
        &self,
        db: &Db,
        session: &mut Session,
        force: bool,
    ) -> Result<(), OAuthError> {
        let now = Utc::now().timestamp();
        if !force && session.expires_at > now + 30 {
            return Ok(());
        }

        // Serialize concurrent refresh attempts for this session (ATProto refresh tokens are single-use!)
        let lock = self.session_refresh_lock(&session.session_id);
        let _guard = lock.lock().await;

        // Reload from DB in case another concurrent request already refreshed the token
        if let Some(latest) = db.get_session(&session.session_id)? {
            let changed = latest.access_token != session.access_token;
            *session = latest;
            if (!force || changed) && session.expires_at > Utc::now().timestamp() + 30 {
                return Ok(());
            }
        }

        let Some(rt) = session.refresh_token.clone() else {
            if force {
                return Err(OAuthError::Protocol(
                    "Session access token expired and no refresh token is available; please sign in again."
                        .into(),
                ));
            }
            return Ok(());
        };

        validate_public_https_url(&session.token_endpoint).await?;

        let client_key = if self.config.is_confidential() {
            Some(self.resolve_client_signing_key(db, session.client_key_kid.as_deref())?)
        } else {
            None
        };

        let base_form = vec![
            ("grant_type", "refresh_token".to_string()),
            ("refresh_token", rt),
            ("client_id", self.config.client_id()),
        ];

        let mut nonce = session.auth_dpop_nonce.clone();
        for attempt in 0..2 {
            let dpop = Self::make_dpop_proof(
                &session.dpop_jwk,
                "POST",
                &session.token_endpoint,
                nonce.as_deref(),
                None,
            )?;
            let mut form = base_form.clone();
            if let Some(ref key) = client_key {
                let assertion = self.make_client_assertion(key, &session.issuer)?;
                form.push((
                    "client_assertion_type",
                    CLIENT_ASSERTION_TYPE_JWT_BEARER.to_string(),
                ));
                form.push(("client_assertion", assertion));
            }
            let resp = self
                .http
                .post(&session.token_endpoint)
                .header("DPoP", dpop)
                .form(&form)
                .send()
                .await?;
            if let Some(hdr) = resp.headers().get("dpop-nonce").and_then(|v| v.to_str().ok()) {
                nonce = Some(hdr.to_string());
            }
            if resp.status().is_success() {
                let tok: TokenResponse = resp.json().await.map_err(|e| {
                    OAuthError::Protocol(format!("refresh token JSON error: {e}"))
                })?;
                if let Some(ref tt) = tok.token_type {
                    if !tt.eq_ignore_ascii_case("dpop") {
                        return Err(OAuthError::Protocol(format!(
                            "refresh returned non-DPoP token_type '{tt}'"
                        )));
                    }
                }
                if tok.sub != session.did {
                    return Err(OAuthError::Protocol(
                        "refresh response sub did not match session DID".into(),
                    ));
                }
                session.access_token = tok.access_token;
                if tok.refresh_token.is_some() {
                    session.refresh_token = tok.refresh_token;
                }
                session.auth_dpop_nonce = nonce;
                session.expires_at =
                    Utc::now().timestamp() + tok.expires_in.unwrap_or(300).clamp(30, 86_400);
                db.save_session(session)?;
                return Ok(());
            }
            let header_nonce_err = header_contains_dpop_nonce_error(&resp);
            let err_text = resp.text().await.unwrap_or_default();
            if attempt == 0
                && (header_nonce_err || err_text.contains("use_dpop_nonce"))
                && nonce.is_some()
            {
                continue;
            }
            return Err(OAuthError::Protocol(format!(
                "Session expired and refresh failed: {err_text}"
            )));
        }
        Err(OAuthError::Protocol(
            "Session refresh failed after DPoP nonce retry".into(),
        ))
    }

    /// Execute an authenticated DPoP POST XRPC request against the user's PDS,
    /// handling both DPoP nonce challenges and expired-token refresh retries cleanly.
    async fn pds_xrpc_post(
        &self,
        db: &Db,
        session: &mut Session,
        nsid: &str,
        body: &serde_json::Value,
    ) -> Result<serde_json::Value, OAuthError> {
        self.ensure_fresh_session(db, session, false).await?;
        let pds_parsed = validate_public_https_url(&session.pds_url).await?;
        let url = format!("{}/xrpc/{nsid}", pds_parsed.origin().ascii_serialization());

        let mut nonce = session.pds_dpop_nonce.clone();
        let mut refreshed_after_401 = false;

        for attempt in 0..3 {
            let dpop = Self::make_dpop_proof(
                &session.dpop_jwk,
                "POST",
                &url,
                nonce.as_deref(),
                Some(&session.access_token),
            )?;

            let resp = self
                .http
                .post(&url)
                .header("Authorization", format!("DPoP {}", session.access_token))
                .header("DPoP", dpop)
                .json(body)
                .send()
                .await?;

            let mut received_new_nonce = false;
            if let Some(hdr) = resp.headers().get("dpop-nonce").and_then(|v| v.to_str().ok()) {
                if nonce.as_deref() != Some(hdr) {
                    received_new_nonce = true;
                }
                nonce = Some(hdr.to_string());
                session.pds_dpop_nonce = nonce.clone();
                let _ = db.save_session(session);
            }

            if resp.status().is_success() {
                let val: serde_json::Value = resp.json().await?;
                return Ok(val);
            }

            let status = resp.status();
            let header_nonce_err = header_contains_dpop_nonce_error(&resp);
            let www_auth = resp
                .headers()
                .get("www-authenticate")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_ascii_lowercase();
            let err_text = resp.text().await.unwrap_or_default();
            let is_nonce_challenge = header_nonce_err
                || err_text.contains("use_dpop_nonce")
                || (status.as_u16() == 401 && received_new_nonce && nonce.is_some());

            if attempt < 2 && is_nonce_challenge && nonce.is_some() {
                continue;
            }

            let is_expired_token = status.as_u16() == 401
                && !is_nonce_challenge
                && (www_auth.contains("invalid_token")
                    || err_text.contains("ExpiredToken")
                    || err_text.contains("InvalidToken")
                    || err_text.contains("invalid_token"));

            if attempt < 2
                && is_expired_token
                && !refreshed_after_401
                && session.refresh_token.is_some()
            {
                refreshed_after_401 = true;
                self.ensure_fresh_session(db, session, true).await?;
                continue;
            }

            return Err(OAuthError::Xrpc(format!(
                "{nsid} failed on PDS ({status}): {err_text}"
            )));
        }

        Err(OAuthError::Xrpc(format!(
            "{nsid} failed after DPoP/token refresh retries"
        )))
    }

    /// Write/update `net.simclusterstates.nation` (`rkey: "self"`) directly to the user's PDS.
    pub async fn put_nation_record(
        &self,
        db: &Db,
        session: &mut Session,
        nation: &NationRecord,
    ) -> Result<RecordWriteResult, OAuthError> {
        let payload = serde_json::json!({
            "repo": session.did,
            "collection": "net.simclusterstates.nation",
            "rkey": "self",
            "record": nation.to_atproto_payload(),
        });
        let res = self
            .pds_xrpc_post(db, session, "com.atproto.repo.putRecord", &payload)
            .await?;
        Ok(RecordWriteResult {
            uri: res
                .get("uri")
                .and_then(|v| v.as_str())
                .unwrap_or(&nation.at_uri)
                .to_string(),
            cid: res
                .get("cid")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
        })
    }

    /// Append a `net.simclusterstates.decision` record to the user's PDS.
    pub async fn create_decision_record(
        &self,
        db: &Db,
        session: &mut Session,
        issue_id: &str,
        issue_title: &str,
        option_id: &str,
        advisor: &str,
        headline: &str,
        deltas: &BTreeMap<String, i64>,
        created_at: &str,
    ) -> Result<RecordWriteResult, OAuthError> {
        let payload = serde_json::json!({
            "repo": session.did,
            "collection": "net.simclusterstates.decision",
            "record": {
                "$type": "net.simclusterstates.decision",
                "issueId": issue_id,
                "issueTitle": issue_title,
                "optionId": option_id,
                "advisor": advisor,
                "headline": headline,
                "deltas": deltas,
                "createdAt": created_at,
            }
        });
        let res = self
            .pds_xrpc_post(db, session, "com.atproto.repo.createRecord", &payload)
            .await?;
        Ok(RecordWriteResult {
            uri: res
                .get("uri")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            cid: res
                .get("cid")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
        })
    }

    /// Optionally post an announcement skeet (`app.bsky.feed.post`) to the user's PDS.
    pub async fn create_bsky_post(
        &self,
        db: &Db,
        session: &mut Session,
        text: &str,
    ) -> Result<RecordWriteResult, OAuthError> {
        let payload = serde_json::json!({
            "repo": session.did,
            "collection": "app.bsky.feed.post",
            "record": {
                "$type": "app.bsky.feed.post",
                "text": text,
                "createdAt": Utc::now().to_rfc3339(),
            }
        });
        let res = self
            .pds_xrpc_post(db, session, "com.atproto.repo.createRecord", &payload)
            .await?;
        Ok(RecordWriteResult {
            uri: res
                .get("uri")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            cid: res
                .get("cid")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
        })
    }

    /// Publicly fetch any ATProto account's `net.simclusterstates.nation/self` record directly from their PDS.
    pub async fn fetch_public_nation(
        &self,
        handle_or_did: &str,
    ) -> Result<Option<NationRecord>, OAuthError> {
        let trimmed = handle_or_did.trim();
        let did = if trimmed.starts_with("did:") {
            validate_did(trimmed)?
        } else {
            self.resolve_handle(trimmed).await?
        };
        let identity = self.resolve_did(&did).await?;
        let url = format!(
            "{}/xrpc/com.atproto.repo.getRecord?repo={}&collection=net.simclusterstates.nation&rkey=self",
            identity.pds_url.trim_end_matches('/'),
            urlencoding::encode(&identity.did)
        );
        let resp = self.http.get(&url).send().await?;
        if resp.status().as_u16() == 400 || resp.status().as_u16() == 404 {
            return Ok(None);
        }
        if !resp.status().is_success() {
            return Err(OAuthError::Xrpc(format!(
                "getRecord failed on {} (HTTP {})",
                identity.pds_url,
                resp.status()
            )));
        }
        let body: serde_json::Value = resp.json().await?;
        let uri = body
            .get("uri")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let cid = body
            .get("cid")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let val = body
            .get("value")
            .ok_or_else(|| OAuthError::Xrpc("missing value in getRecord".into()))?;

        let stats_map: BTreeMap<String, i64> = val
            .get("stats")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        let flag: FlagSpec = val
            .get("flag")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        let policies: Vec<String> = val
            .get("policies")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        let headlines: Vec<String> = val
            .get("recentHeadlines")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();

        let now = Utc::now().to_rfc3339();
        Ok(Some(NationRecord {
            did: identity.did,
            handle: identity.handle,
            pds_url: identity.pds_url,
            at_uri: uri,
            cid,
            name: val
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("Unnamed State")
                .to_string(),
            pretitle: val
                .get("pretitle")
                .and_then(|v| v.as_str())
                .unwrap_or("The Republic of")
                .to_string(),
            motto: val
                .get("motto")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            currency: val
                .get("currency")
                .and_then(|v| v.as_str())
                .unwrap_or("Compute Credits")
                .to_string(),
            animal: val
                .get("animal")
                .and_then(|v| v.as_str())
                .unwrap_or("Shoggoth")
                .to_string(),
            capital: val
                .get("capital")
                .and_then(|v| v.as_str())
                .unwrap_or("Latent City")
                .to_string(),
            leader: val
                .get("leader")
                .and_then(|v| v.as_str())
                .unwrap_or("First Operator")
                .to_string(),
            religion: val
                .get("religion")
                .and_then(|v| v.as_str())
                .unwrap_or("Bayesianism")
                .to_string(),
            region: val
                .get("region")
                .and_then(|v| v.as_str())
                .unwrap_or("The Simcluster")
                .to_string(),
            classification: val
                .get("classification")
                .and_then(|v| v.as_str())
                .unwrap_or("Inoffensive Centrist Democracy")
                .to_string(),
            population: val
                .get("population")
                .and_then(|v| v.as_i64())
                .unwrap_or(5_000_000),
            issues_answered: val
                .get("issuesAnswered")
                .and_then(|v| v.as_i64())
                .unwrap_or(0),
            flag,
            stats: stats_map,
            policies,
            recent_headlines: headlines,
            is_demo: false,
            created_at: val
                .get("createdAt")
                .and_then(|v| v.as_str())
                .unwrap_or(&now)
                .to_string(),
            updated_at: val
                .get("updatedAt")
                .and_then(|v| v.as_str())
                .unwrap_or(&now)
                .to_string(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::{VerifyingKey, signature::Verifier};
    use std::path::{Path, PathBuf};

    fn test_confidential_config() -> Config {
        Config {
            bind_host: "127.0.0.1".into(),
            port: 3000,
            db_path: PathBuf::from(":memory:"),
            data_dir: PathBuf::from("data"),
            public_url: Some("https://states.eriskii.net".into()),
            issue_interval_secs: 7200,
            max_queued_issues: 5,
            allow_instant_draw: false,
        }
    }

    #[test]
    fn dpop_proof_is_valid_es256_jwt() {
        let jwk = AtprotoOAuthClient::generate_dpop_jwk();
        let proof = AtprotoOAuthClient::make_dpop_proof(
            &jwk,
            "POST",
            "https://bsky.social/oauth/par?foo=bar#frag",
            Some("test-nonce-123"),
            Some("access-token-abc"),
        )
        .expect("dpop proof");

        let parts: Vec<&str> = proof.split('.').collect();
        assert_eq!(parts.len(), 3);

        let header: serde_json::Value =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[0]).unwrap()).unwrap();
        let claims: serde_json::Value =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();

        assert_eq!(header["typ"], "dpop+jwt");
        assert_eq!(header["alg"], "ES256");
        assert_eq!(header["jwk"]["crv"], "P-256");
        assert_eq!(claims["htm"], "POST");
        assert_eq!(claims["htu"], "https://bsky.social/oauth/par");
        assert_eq!(claims["nonce"], "test-nonce-123");
        assert!(claims["ath"].as_str().is_some());

        let sk = SecretKey::from_jwk_str(&jwk).unwrap();
        let vk = VerifyingKey::from(&sk.public_key());
        let sig_bytes = URL_SAFE_NO_PAD.decode(parts[2]).unwrap();
        let sig = Signature::from_slice(&sig_bytes).unwrap();
        let signing_input = format!("{}.{}", parts[0], parts[1]);
        vk.verify(signing_input.as_bytes(), &sig)
            .expect("ES256 signature must verify");
    }

    #[test]
    fn confidential_client_assertion_and_jwks_verify() {
        let cfg = test_confidential_config();
        let client = AtprotoOAuthClient::new(cfg.clone());
        let db = Db::open(Path::new(":memory:")).expect("in-memory db");

        // Client metadata advertises private_key_jwt + ES256 + jwks_uri (and NOT inline jwks)
        let meta = cfg.client_metadata_json();
        assert_eq!(meta["token_endpoint_auth_method"], "private_key_jwt");
        assert_eq!(meta["token_endpoint_auth_signing_alg"], "ES256");
        assert_eq!(meta["jwks_uri"], "https://states.eriskii.net/oauth/jwks.json");
        assert!(meta.get("jwks").is_none());
        assert_eq!(meta["application_type"], "web");

        // Key creation is stable across calls
        let k1 = client.ensure_client_signing_key(&db).unwrap();
        let k2 = client.ensure_client_signing_key(&db).unwrap();
        assert_eq!(k1.kid, k2.kid);

        // JWKS exposes public key only (strictly NO private "d" parameter!)
        let jwks = client.jwks_json(&db).unwrap();
        let arr = jwks["keys"].as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["kid"], k1.kid);
        assert_eq!(arr[0]["alg"], "ES256");
        assert_eq!(arr[0]["use"], "sig");
        assert!(arr[0].get("d").is_none(), "private parameter 'd' must never be exposed in JWKS");

        // Client assertion verifies against the key and has unique jti per call
        let jwt1 = client.make_client_assertion(&k1, "https://bsky.social").unwrap();
        let jwt2 = client.make_client_assertion(&k1, "https://bsky.social").unwrap();
        assert_ne!(jwt1, jwt2);

        let parts: Vec<&str> = jwt1.split('.').collect();
        assert_eq!(parts.len(), 3);
        let hdr: serde_json::Value =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[0]).unwrap()).unwrap();
        let clm: serde_json::Value =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();
        assert_eq!(hdr["alg"], "ES256");
        assert_eq!(hdr["kid"], k1.kid);
        assert_eq!(clm["iss"], "https://states.eriskii.net/oauth/client-metadata.json");
        assert_eq!(clm["sub"], "https://states.eriskii.net/oauth/client-metadata.json");
        assert_eq!(clm["aud"], "https://bsky.social");
        assert!(clm["jti"].as_str().is_some());
        assert!(clm["exp"].as_i64().unwrap() - clm["iat"].as_i64().unwrap() == 60);

        let sk = SecretKey::from_jwk_str(&k1.jwk_private).unwrap();
        let vk = VerifyingKey::from(&sk.public_key());
        let sig_bytes = URL_SAFE_NO_PAD.decode(parts[2]).unwrap();
        let sig = Signature::from_slice(&sig_bytes).unwrap();
        vk.verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &sig)
            .expect("client_assertion signature must verify");
    }

    #[test]
    fn ssrf_and_input_validation_blocks_unsafe_targets() {
        for bad in [
            "http://bsky.social",
            "https://localhost/x",
            "https://foo.localhost/x",
            "https://service.local",
            "https://127.0.0.1/x",
            "https://169.254.169.254/latest/meta-data/",
            "https://10.0.0.1/",
            "https://172.16.0.1/",
            "https://192.168.1.1/",
            "https://100.64.0.1/",
            "https://[::1]/",
            "https://[fe80::1]/",
            "https://[fc00::1]/",
            "https://[::ffff:127.0.0.1]/",
            "https://user:pass@bsky.social/",
        ] {
            assert!(
                validate_public_https_url_syntax(bad).is_err(),
                "expected SSRF validator to reject '{bad}'"
            );
        }

        assert!(validate_public_https_url_syntax("https://bsky.social").is_ok());
        assert!(validate_public_https_url_syntax("https://pds.eriskii.net/xrpc").is_ok());

        assert!(validate_handle("eriskii.net").is_ok());
        assert!(validate_handle("@norvid-studies.bsky.social").is_ok());
        assert!(validate_handle("127.0.0.1").is_err());
        assert!(validate_handle("evil.local").is_err());
        assert!(validate_handle("foo/bar.com").is_err());

        assert!(validate_did("did:plc:z72i7hdynmk6r22z27h6tvur").is_ok());
        assert!(validate_did("did:web:eriskii.net").is_ok());
        assert!(validate_did("did:plc:tooshort").is_err());
        assert!(validate_did("did:web:localhost").is_err());
        assert!(validate_did("did:key:z6MkhaXgBZDvotDkL5257faiztiGiC2QtKLGpbnnEGta2doK").is_err());
    }

    #[tokio::test]
    async fn expired_oauth_state_is_rejected() {
        let cfg = test_confidential_config();
        let client = AtprotoOAuthClient::new(cfg);
        let db = Db::open(Path::new(":memory:")).expect("in-memory db");

        db.save_oauth_state(&PendingOAuthState {
            state: "expired-state-123".into(),
            pkce_verifier: "verifier".into(),
            dpop_jwk: AtprotoOAuthClient::generate_dpop_jwk(),
            did: None,
            handle: None,
            pds_url: "https://bsky.social".into(),
            auth_server: "https://bsky.social".into(),
            token_endpoint: "https://bsky.social/oauth/token".into(),
            issuer: "https://bsky.social".into(),
            dpop_nonce: None,
            client_key_kid: None,
            created_at: Utc::now().timestamp() - 900,
        })
        .unwrap();

        let err = client
            .complete_callback(&db, "expired-state-123", "code123", "https://bsky.social")
            .await
            .expect_err("expired state must be rejected");
        assert!(err.to_string().contains("expired"));
    }

    #[test]
    fn pkce_s256_matches_rfc7636_vector() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let expected = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
        assert_eq!(AtprotoOAuthClient::pkce_s256(verifier), expected);
    }
}
