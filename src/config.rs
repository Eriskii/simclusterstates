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
        serde_json::json!({
            "client_id": self.client_id(),
            "client_name": "sim(cluster)states",
            "client_uri": self.base_url(),
            "redirect_uris": [self.redirect_uri()],
            "scope": self.oauth_scope(),
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
            "token_endpoint_auth_method": "none",
            "application_type": if self.is_loopback() { "native" } else { "web" },
            "dpop_bound_access_tokens": true
        })
    }
}
