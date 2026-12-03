use std::collections::BTreeMap;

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
use crate::db::{Db, NationRecord, PendingOAuthState, Session};
use crate::game::flags::FlagSpec;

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
    authorization_servers: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct AuthServerMeta {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    pushed_authorization_request_endpoint: Option<String>,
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
}

impl AtprotoOAuthClient {
    pub fn new(config: Config) -> Self {
        let http = Client::builder()
            .user_agent("simclusterstates/0.1 (+https://github.com/Eriskii/simclusterstates)")
            .build()
            .expect("reqwest client build");
        Self { http, config }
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
        let pk = sk.public_key();
        let point = pk.to_encoded_point(false);
        let x = point
            .x()
            .ok_or_else(|| OAuthError::Protocol("missing EC x coordinate".into()))?;
        let y = point
            .y()
            .ok_or_else(|| OAuthError::Protocol("missing EC y coordinate".into()))?;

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
                "x": URL_SAFE_NO_PAD.encode(x),
                "y": URL_SAFE_NO_PAD.encode(y),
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

    /// Resolve a handle (e.g. `eriskii.net` or `alice.bsky.social`) to a DID.
    pub async fn resolve_handle(&self, raw_handle: &str) -> Result<String, OAuthError> {
        let handle = raw_handle.trim().trim_start_matches('@').to_lowercase();
        if handle.is_empty() || !handle.contains('.') {
            return Err(OAuthError::InvalidInput(format!(
                "'{raw_handle}' does not look like an ATProto handle, DID, or PDS URL"
            )));
        }

        // 1. Try HTTPS well-known atproto-did
        let wk_url = format!("https://{handle}/.well-known/atproto-did");
        if let Ok(resp) = self.http.get(&wk_url).send().await {
            if resp.status().is_success() {
                if let Ok(txt) = resp.text().await {
                    let trimmed = txt.trim();
                    if trimmed.starts_with("did:") {
                        return Ok(trimmed.to_string());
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
        body.get("did")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| OAuthError::Resolution(format!("no DID returned for '@{handle}'")))
    }

    /// Resolve a DID (`did:plc:...` or `did:web:...`) to its PDS URL and canonical handle.
    pub async fn resolve_did(&self, did: &str) -> Result<ResolvedIdentity, OAuthError> {
        let doc_url = if did.starts_with("did:plc:") {
            format!("https://plc.directory/{did}")
        } else if let Some(rest) = did.strip_prefix("did:web:") {
            let domain = rest.split(':').next().unwrap_or(rest);
            format!("https://{domain}/.well-known/did.json")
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

        let pds_url = doc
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

        let handle = doc
            .get("alsoKnownAs")
            .and_then(|v| v.as_array())
            .and_then(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str())
                    .find_map(|s| s.strip_prefix("at://"))
            })
            .unwrap_or(did)
            .to_string();

        Ok(ResolvedIdentity {
            did: did.to_string(),
            handle,
            pds_url,
        })
    }

    async fn discover_auth_server(&self, pds_or_as_url: &str) -> Result<(String, AuthServerMeta), OAuthError> {
        let base = pds_or_as_url.trim_end_matches('/');

        // First try Protected Resource Metadata (standard for a PDS)
        let pr_url = format!("{base}/.well-known/oauth-protected-resource");
        let auth_server = if let Ok(resp) = self.http.get(&pr_url).send().await {
            if resp.status().is_success() {
                let pr: ProtectedResourceMeta = resp.json().await.map_err(|e| {
                    OAuthError::Discovery(format!("invalid protected resource metadata: {e}"))
                })?;
                pr.authorization_servers
                    .into_iter()
                    .next()
                    .ok_or_else(|| OAuthError::Discovery("no authorization_servers listed".into()))?
                    .trim_end_matches('/')
                    .to_string()
            } else {
                base.to_string()
            }
        } else {
            base.to_string()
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

        Ok((auth_server, meta))
    }

    /// Initiate ATProto PDS OAuth 2.0 login (handle, DID, or PDS URL) using PAR + PKCE + DPoP.
    pub async fn start_login(&self, db: &Db, raw_input: &str) -> Result<String, OAuthError> {
        let input = raw_input.trim();
        if input.is_empty() {
            return Err(OAuthError::InvalidInput(
                "Please enter your Bluesky/ATProto handle, DID, or PDS URL.".into(),
            ));
        }

        let (did, handle, pds_url, login_hint) = if input.starts_with("https://") || input.starts_with("http://") {
            let parsed = Url::parse(input)
                .map_err(|e| OAuthError::InvalidInput(format!("invalid URL: {e}")))?;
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

        let dpop_jwk = Self::generate_dpop_jwk();
        let pkce_verifier = Self::generate_random_token(32);
        let code_challenge = Self::pkce_s256(&pkce_verifier);
        let state = Self::generate_random_token(24);
        let client_id = self.config.client_id();
        let redirect_uri = self.config.redirect_uri();
        let scope = self.config.oauth_scope();

        let mut form: Vec<(&str, String)> = vec![
            ("response_type", "code".to_string()),
            ("client_id", client_id.clone()),
            ("redirect_uri", redirect_uri),
            ("scope", scope.to_string()),
            ("state", state.clone()),
            ("code_challenge", code_challenge),
            ("code_challenge_method", "S256".to_string()),
        ];
        if let Some(hint) = login_hint {
            form.push(("login_hint", hint));
        }

        // Execute PAR with automatic DPoP nonce retry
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
            let err_text = resp.text().await.unwrap_or_default();
            if attempt == 0 && err_text.contains("use_dpop_nonce") && nonce.is_some() {
                continue;
            }
            return Err(OAuthError::Protocol(format!(
                "PAR request failed ({status}): {err_text}"
            )));
        }

        let par = par_resp_opt
            .ok_or_else(|| OAuthError::Protocol("PAR failed after DPoP nonce retry".into()))?;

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

    /// Complete ATProto OAuth callback, verify `iss` & DID authority, exchange code for DPoP tokens.
    pub async fn complete_callback(
        &self,
        db: &Db,
        state: &str,
        code: &str,
        iss: &str,
    ) -> Result<Session, OAuthError> {
        let pending = db
            .take_oauth_state(state)?
            .ok_or_else(|| OAuthError::Protocol("Unknown or expired OAuth state.".into()))?;

        if iss.trim_end_matches('/') != pending.issuer.trim_end_matches('/') {
            return Err(OAuthError::Protocol(format!(
                "Issuer mismatch on callback: expected {}, got {iss}",
                pending.issuer
            )));
        }

        let client_id = self.config.client_id();
        let redirect_uri = self.config.redirect_uri();
        let form = vec![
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
            let err_text = resp.text().await.unwrap_or_default();
            if attempt == 0 && err_text.contains("use_dpop_nonce") && nonce.is_some() {
                continue;
            }
            return Err(OAuthError::Protocol(format!(
                "Token exchange failed ({status}): {err_text}"
            )));
        }

        let tok = token_opt
            .ok_or_else(|| OAuthError::Protocol("Token exchange failed after retry".into()))?;

        if let Some(ref expected_did) = pending.did {
            if expected_did != &tok.sub {
                return Err(OAuthError::Protocol(format!(
                    "Token sub ({}) did not match expected DID ({expected_did})",
                    tok.sub
                )));
            }
        }

        // Verify the returned `sub` DID's PDS actually authorizes `pending.issuer`
        let identity = self.resolve_did(&tok.sub).await?;
        let (_, verified_as) = self.discover_auth_server(&identity.pds_url).await?;
        if verified_as.issuer.trim_end_matches('/') != pending.issuer.trim_end_matches('/') {
            return Err(OAuthError::Protocol(
                "Authorization server is not authoritative for the returned DID's PDS.".into(),
            ));
        }

        let now = Utc::now().timestamp();
        let expires_at = now + tok.expires_in.unwrap_or(300);
        let session = Session {
            session_id: Self::generate_random_token(32),
            did: identity.did,
            handle: identity.handle,
            pds_url: identity.pds_url,
            auth_server: pending.auth_server,
            token_endpoint: pending.token_endpoint,
            access_token: tok.access_token,
            refresh_token: tok.refresh_token,
            dpop_jwk: pending.dpop_jwk,
            auth_dpop_nonce: nonce,
            pds_dpop_nonce: None,
            expires_at,
            created_at: now,
        };
        db.save_session(&session)?;
        Ok(session)
    }

    async fn ensure_fresh_session(&self, db: &Db, session: &mut Session) -> Result<(), OAuthError> {
        let now = Utc::now().timestamp();
        if session.expires_at > now + 30 {
            return Ok(());
        }
        let Some(ref rt) = session.refresh_token else {
            return Ok(());
        };
        let form = vec![
            ("grant_type", "refresh_token".to_string()),
            ("refresh_token", rt.clone()),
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
                session.access_token = tok.access_token;
                if tok.refresh_token.is_some() {
                    session.refresh_token = tok.refresh_token;
                }
                session.auth_dpop_nonce = nonce;
                session.expires_at = Utc::now().timestamp() + tok.expires_in.unwrap_or(300);
                db.save_session(session)?;
                return Ok(());
            }
            let err_text = resp.text().await.unwrap_or_default();
            if attempt == 0 && err_text.contains("use_dpop_nonce") && nonce.is_some() {
                continue;
            }
            return Err(OAuthError::Protocol(format!(
                "Session expired and refresh failed: {err_text}"
            )));
        }
        Ok(())
    }

    /// Execute an authenticated DPoP POST XRPC request against the user's PDS.
    async fn pds_xrpc_post(
        &self,
        db: &Db,
        session: &mut Session,
        nsid: &str,
        body: &serde_json::Value,
    ) -> Result<serde_json::Value, OAuthError> {
        self.ensure_fresh_session(db, session).await?;
        let url = format!("{}/xrpc/{nsid}", session.pds_url.trim_end_matches('/'));

        let mut nonce = session.pds_dpop_nonce.clone();
        for attempt in 0..2 {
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

            if let Some(hdr) = resp.headers().get("dpop-nonce").and_then(|v| v.to_str().ok()) {
                nonce = Some(hdr.to_string());
                session.pds_dpop_nonce = nonce.clone();
                let _ = db.save_session(session);
            }

            if resp.status().is_success() {
                let val: serde_json::Value = resp.json().await?;
                return Ok(val);
            }

            let status = resp.status();
            let err_text = resp.text().await.unwrap_or_default();
            if attempt == 0
                && (err_text.contains("use_dpop_nonce") || status.as_u16() == 401)
                && nonce.is_some()
            {
                continue;
            }
            return Err(OAuthError::Xrpc(format!(
                "{nsid} failed on PDS ({status}): {err_text}"
            )));
        }

        Err(OAuthError::Xrpc(format!(
            "{nsid} failed after DPoP nonce retry"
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
            trimmed.to_string()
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

        // Verify signature against the secret key's public key
        let sk = SecretKey::from_jwk_str(&jwk).unwrap();
        let vk = VerifyingKey::from(&sk.public_key());
        let sig_bytes = URL_SAFE_NO_PAD.decode(parts[2]).unwrap();
        let sig = Signature::from_slice(&sig_bytes).unwrap();
        let signing_input = format!("{}.{}", parts[0], parts[1]);
        vk.verify(signing_input.as_bytes(), &sig)
            .expect("ES256 signature must verify");
    }

    #[test]
    fn pkce_s256_matches_rfc7636_vector() {
        // RFC 7636 Appendix B test vector
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let expected = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
        assert_eq!(AtprotoOAuthClient::pkce_s256(verifier), expected);
    }
}
