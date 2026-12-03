use std::env;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Config {
    pub bind_host: String,
    pub port: u16,
    pub db_path: PathBuf,
    pub data_dir: PathBuf,
    pub public_url: Option<String>,
    /// Seconds between automatic issue grants (default 7200 = 1 issue every 2 hours).
    pub issue_interval_secs: i64,
    /// Maximum number of queued active issues per nation (classic NationStates cap = 5).
    pub max_queued_issues: usize,
    /// Optional dev override allowing manual instant issue drawing.
    pub allow_instant_draw: bool,
}

impl Config {
    pub fn from_env() -> Self {
        let _ = dotenvy::dotenv();
        let bind_host = env::var("BIND_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
        let port = env::var("PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(3000);
        let db_path = PathBuf::from(
            env::var("DB_PATH").unwrap_or_else(|_| "simclusterstates.db".to_string()),
        );
        let data_dir = PathBuf::from(env::var("DATA_DIR").unwrap_or_else(|_| "data".to_string()));
        let public_url = env::var("PUBLIC_URL")
            .ok()
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty());
        if let Some(ref url_str) = public_url {
            let parsed = url::Url::parse(url_str)
                .unwrap_or_else(|e| panic!("Invalid PUBLIC_URL '{url_str}': {e}"));
            assert!(
                parsed.scheme() == "https",
                "PUBLIC_URL must use https:// for ATProto web OAuth, got '{url_str}'"
            );
            assert!(
                parsed.query().is_none() && parsed.fragment().is_none(),
                "PUBLIC_URL must not contain query or fragment: '{url_str}'"
            );
        }
        let issue_interval_secs = env::var("ISSUE_INTERVAL_SECS")
            .ok()
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|&v| v > 0)
            .unwrap_or(7200);
        let max_queued_issues = env::var("MAX_QUEUED_ISSUES")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|&v| v > 0)
            .unwrap_or(5);
        let allow_instant_draw = env::var("ALLOW_INSTANT_DRAW").as_deref() == Ok("1");

        Self {
            bind_host,
            port,
            db_path,
            data_dir,
            public_url,
            issue_interval_secs,
            max_queued_issues,
            allow_instant_draw,
        }
    }

    pub fn is_loopback(&self) -> bool {
        self.public_url.is_none()
    }

    pub fn base_url(&self) -> String {
        if let Some(ref pub_url) = self.public_url {
            pub_url.clone()
        } else {
            format!("http://127.0.0.1:{}", self.port)
        }
    }

    pub fn redirect_uri(&self) -> String {
        format!("{}/oauth/callback", self.base_url())
    }

    pub fn jwks_uri(&self) -> Option<String> {
        self.public_url
            .as_ref()
            .map(|pub_url| format!("{pub_url}/oauth/jwks.json"))
    }

    pub fn is_confidential(&self) -> bool {
        !self.is_loopback()
    }

    pub fn expected_origin(&self) -> String {
        url::Url::parse(&self.base_url())
            .map(|u| u.origin().ascii_serialization())
            .unwrap_or_else(|_| self.base_url())
    }

    /// Optional URL path prefix extracted from `PUBLIC_URL` (e.g. `""` or `"/simclusterstates"`).
    pub fn base_path(&self) -> String {
        let Some(ref pub_url) = self.public_url else {
            return String::new();
        };
        url::Url::parse(pub_url)
            .ok()
            .map(|u| u.path().trim_end_matches('/').to_string())
            .filter(|p| !p.is_empty() && p != "/")
            .unwrap_or_default()
    }

    /// Prefix an internal root-relative path (e.g. `"/my-nation?notice=..."`) with `base_path()`.
    pub fn url_path(&self, path: &str) -> String {
        let bp = self.base_path();
        if bp.is_empty() {
            return path.to_string();
        }
        if path == "/" {
            format!("{bp}/")
        } else if path.starts_with("/?") {
            format!("{bp}/{path_rest}", path_rest = &path[1..])
        } else if path.starts_with('/') {
            format!("{bp}{path}")
        } else {
            format!("{bp}/{path}")
        }
    }

    pub fn cookie_path(&self) -> String {
        let bp = self.base_path();
        if bp.is_empty() {
            "/".to_string()
        } else {
            bp
        }
    }

    pub fn session_max_age_secs(&self) -> i64 {
        if self.is_confidential() {
            14 * 86_400
        } else {
            86_400
        }
    }

    pub fn oauth_scope(&self) -> &'static str {
        "atproto transition:generic"
    }

    /// ATProto OAuth client_id:
    /// - Public HTTPS web deployment: `{PUBLIC_URL}/oauth/client-metadata.json`
    /// - Local loopback development: `http://localhost?redirect_uri=...&scope=...`
    ///   per https://atproto.com/specs/oauth#localhost-client-development
    pub fn client_id(&self) -> String {
        if let Some(ref pub_url) = self.public_url {
            format!("{}/oauth/client-metadata.json", pub_url)
        } else {
            format!(
                "http://localhost?redirect_uri={}&scope={}",
                urlencoding::encode(&self.redirect_uri()),
                urlencoding::encode(self.oauth_scope())
            )
        }
    }

    pub fn client_metadata_json(&self) -> serde_json::Value {
        if let Some(jwks_uri) = self.jwks_uri() {
            serde_json::json!({
                "client_id": self.client_id(),
                "client_name": "sim(cluster)states",
                "client_uri": self.base_url(),
                "redirect_uris": [self.redirect_uri()],
                "scope": self.oauth_scope(),
                "grant_types": ["authorization_code", "refresh_token"],
                "response_types": ["code"],
                "token_endpoint_auth_method": "private_key_jwt",
                "token_endpoint_auth_signing_alg": "ES256",
                "jwks_uri": jwks_uri,
                "application_type": "web",
                "dpop_bound_access_tokens": true
            })
        } else {
            serde_json::json!({
                "client_id": self.client_id(),
                "client_name": "sim(cluster)states",
                "client_uri": self.base_url(),
                "redirect_uris": [self.redirect_uri()],
                "scope": self.oauth_scope(),
                "grant_types": ["authorization_code", "refresh_token"],
                "response_types": ["code"],
                "token_endpoint_auth_method": "none",
                "application_type": "native",
                "dpop_bound_access_tokens": true
            })
        }
    }
}
