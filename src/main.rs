mod config;
mod db;
mod game;
mod oauth;
mod routes;
mod views;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::header::{HeaderName, HeaderValue, ORIGIN, REFERER};
use axum::http::{Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;
use url::Url;

use crate::config::Config;
use crate::db::Db;
use crate::game::GameData;
use crate::oauth::AtprotoOAuthClient;
use crate::routes::{AppState, seed_demo_nations_if_empty};

fn origin_matches(config: &Config, candidate: &str) -> bool {
    let Ok(parsed) = Url::parse(candidate.trim()) else {
        return false;
    };
    let origin = parsed.origin().ascii_serialization();
    if origin == config.expected_origin() {
        return true;
    }
    if config.is_loopback() {
        let port = config.port;
        if origin == format!("http://127.0.0.1:{port}")
            || origin == format!("http://localhost:{port}")
            || origin == format!("http://[::1]:{port}")
        {
            return true;
        }
    }
    false
}

async fn csrf_and_security_headers(
    State(state): State<Arc<AppState>>,
    req: Request,
    next: Next,
) -> Response {
    let is_mutating = matches!(
        *req.method(),
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    );
    if is_mutating {
        let headers = req.headers();
        if let Some(sfs) = headers
            .get("sec-fetch-site")
            .and_then(|v| v.to_str().ok())
        {
            if sfs.eq_ignore_ascii_case("cross-site") {
                return (
                    StatusCode::FORBIDDEN,
                    "Cross-site request blocked by CSRF protection.",
                )
                    .into_response();
            }
        }

        let origin_hdr = headers.get(ORIGIN).and_then(|v| v.to_str().ok());
        let referer_hdr = headers.get(REFERER).and_then(|v| v.to_str().ok());
        let allowed = match (origin_hdr, referer_hdr) {
            (Some(origin), _) => origin_matches(&state.config, origin),
            (None, Some(referer)) => origin_matches(&state.config, referer),
            // In production HTTPS mode require Origin or Referer on all state-changing POSTs
            (None, None) => state.config.is_loopback(),
        };
        if !allowed {
            return (
                StatusCode::FORBIDDEN,
                "Origin mismatch: cross-origin POST rejected by CSRF protection.",
            )
                .into_response();
        }
    }

    let mut resp = next.run(req).await;
    let h = resp.headers_mut();
    h.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        HeaderName::from_static("x-frame-options"),
        HeaderValue::from_static("DENY"),
    );
    h.insert(
        HeaderName::from_static("referrer-policy"),
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    h.insert(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("camera=(), microphone=(), geolocation=()"),
    );
    if !state.config.is_loopback() {
        h.insert(
            HeaderName::from_static("strict-transport-security"),
            HeaderValue::from_static("max-age=31536000; includeSubDomains"),
        );
    }
    resp
}

pub fn build_router(state: Arc<AppState>) -> Router {
    let base_path = state.config.base_path();
    let inner = Router::new()
        .route("/", get(routes::home))
        .route("/login", get(routes::login_page))
        .route("/oauth/start", post(routes::oauth_start))
        .route("/oauth/callback", get(routes::oauth_callback))
        .route("/oauth/client-metadata.json", get(routes::oauth_client_metadata))
        .route("/oauth/jwks.json", get(routes::oauth_jwks))
        .route("/logout", post(routes::logout))
        .route("/found", get(routes::found_page).post(routes::found_submit))
        .route("/my-nation", get(routes::my_nation))
        .route("/my-nation/sync", post(routes::my_nation_resync))
        .route("/nation/{did}", get(routes::view_nation))
        .route("/browse", get(routes::browse_nations))
        .route("/browse/sync", post(routes::browse_sync))
        .route("/census", get(routes::census_default))
        .route("/census/{stat_id}", get(routes::census_stat))
        .route("/policies", get(routes::policies_page))
        .route("/dimensions", get(routes::dimensions_page))
        .route("/issues", get(routes::issues_inbox))
        .route("/issues/draw", post(routes::issues_draw))
        .route("/issues/{id}", get(routes::issue_detail))
        .route("/issues/{id}/resolve", post(routes::issue_resolve))
        .route("/issues/{id}/dismiss", post(routes::issue_dismiss))
        .route("/codex", get(routes::codex_list))
        .route("/codex/{id}", get(routes::codex_preview))
        .route("/report", get(routes::cultural_report))
        .route("/api/flag-preview", get(routes::api_flag_preview))
        .route("/api/nations", get(routes::api_nations))
        .route("/api/stats", get(routes::api_stats))
        .route("/api/policies", get(routes::api_policies))
        .route("/api/issues", get(routes::api_issues))
        .nest_service("/static", ServeDir::new("static"));

    let router = if base_path.is_empty() {
        inner
    } else {
        Router::new()
            .route(&format!("{base_path}/"), get(routes::home))
            .nest(&base_path, inner)
    };

    router
        .layer(middleware::from_fn_with_state(
            state.clone(),
            csrf_and_security_headers,
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("simclusterstates=info,tower_http=info")),
        )
        .init();

    let config = Config::from_env();
    let db = Db::open(&config.db_path).expect("failed to open SQLite database");
    let data = GameData::load(&config.data_dir).expect("failed to load game data");

    if std::env::var("SEED_DEMO").as_deref() != Ok("0") {
        seed_demo_nations_if_empty(&db, &data);
    }

    tracing::info!(
        "Loaded {} stats ({} NS, {} Sim), {} policies ({} bidirectional pairs), {} issues ({} Classic NS, {} Simcluster)",
        data.stats.len(),
        data.official_stat_count(),
        data.simcluster_stat_count(),
        data.policies.len(),
        data.policies.len() / 2,
        data.issues.len(),
        data.classic_issue_count(),
        data.simcluster_issue_count(),
    );
    tracing::info!(
        "Issue cadence: 1 issue every {}s (max {} queued)",
        config.issue_interval_secs,
        config.max_queued_issues
    );
    tracing::info!("OAuth client_id: {}", config.client_id());
    tracing::info!("OAuth redirect_uri: {}", config.redirect_uri());
    if !config.base_path().is_empty() {
        tracing::info!("Mounted under base_path: {}", config.base_path());
    }

    let oauth = AtprotoOAuthClient::new(config.clone());
    if config.is_confidential() {
        let key = oauth
            .ensure_client_signing_key(&db)
            .expect("failed to initialize confidential OAuth signing key");
        tracing::info!(
            "Confidential OAuth client enabled (private_key_jwt ES256, kid={}, jwks_uri={})",
            key.kid,
            config.jwks_uri().unwrap_or_default()
        );
    }

    let bind_addr: SocketAddr = format!("{}:{}", config.bind_host, config.port)
        .parse()
        .expect("invalid BIND_HOST/PORT");

    let state = Arc::new(AppState {
        config,
        db,
        oauth,
        data,
    });

    let app = build_router(state);
    let listener = tokio::net::TcpListener::bind(bind_addr)
        .await
        .expect("failed to bind TCP listener");

    tracing::info!("sim(cluster)states listening on http://{bind_addr}");
    axum::serve(listener, app).await.expect("server error");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn assert_no_floats(val: &serde_json::Value) {
        match val {
            serde_json::Value::Number(n) => {
                assert!(
                    n.is_i64() || n.is_u64(),
                    "ATProto DAG-CBOR forbids floats, found: {n}"
                );
            }
            serde_json::Value::Array(arr) => {
                for item in arr {
                    assert_no_floats(item);
                }
            }
            serde_json::Value::Object(map) => {
                for (_, v) in map {
                    assert_no_floats(v);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn full_game_data_validates_and_renders_cleanly() {
        let data = GameData::load(Path::new("data")).expect("load data/");
        assert!(data.stats.len() >= 86);
        assert!(data.simcluster_stat_count() >= 36);
        assert!(
            data.policies.len() >= 150,
            "expected >= 150 policies (75 pairs), got {}",
            data.policies.len()
        );
        // Verify every policy's opposite_id exists and is symmetric!
        for p in &data.policies {
            let opp = data
                .policy(&p.opposite_id)
                .unwrap_or_else(|| panic!("policy {} missing opposite {}", p.id, p.opposite_id));
            assert_eq!(opp.opposite_id, p.id);
            assert_eq!(opp.pair_id, p.pair_id);
        }

        // Verify EVERY stat has a real bespoke SVG icon
        for s in &data.stats {
            let ico = game::icons::stat_icon(&s.id);
            assert!(ico.contains("<svg ") && ico.contains("</svg>"));
        }

        assert!(
            data.issues.len() >= 700,
            "expected >= 700 total issues (350 simcluster + 350 classic NS), got {}",
            data.issues.len()
        );
        assert!(
            data.classic_issue_count() >= 350,
            "expected >= 350 classic NationStates issues, got {}",
            data.classic_issue_count()
        );

        let db = Db::open(Path::new(":memory:")).expect("in-memory db");
        seed_demo_nations_if_empty(&db, &data);
        let nations = db.list_nations().expect("list nations");
        assert!(nations.len() >= 7);

        for n in &nations {
            assert_no_floats(&n.to_atproto_payload());
        }

        let mut seen_titles = std::collections::HashSet::new();
        let sample = &nations[0];
        for issue in &data.issues {
            assert!(
                seen_titles.insert(issue.title.trim().to_lowercase()),
                "duplicate issue title: {}",
                issue.title
            );
            assert!(issue.options.len() >= 2);
            for opt in &issue.options {
                assert!(!opt.effects.is_empty());
                for stat_id in opt.effects.keys() {
                    assert!(
                        data.stat(stat_id).is_some(),
                        "issue {} option {} references unknown stat '{}'",
                        issue.id,
                        opt.id,
                        stat_id
                    );
                }
                if let Some(ref pid) = opt.enacts_policy {
                    assert!(
                        data.policy(pid).is_some(),
                        "issue {} option {} references unknown policy '{}'",
                        issue.id,
                        opt.id,
                        pid
                    );
                }
            }
            let rendered = game::issues::render_issue(issue, sample, 999, &data);
            assert!(
                !rendered.title.contains("@@") && !rendered.summary.contains("@@"),
                "unexpanded macro in issue {}",
                issue.id
            );
            for opt in &rendered.options {
                assert!(
                    !opt.advisor.contains("@@")
                        && !opt.quote.contains("@@")
                        && !opt.headline.contains("@@"),
                    "unexpanded macro in issue {} option {}",
                    issue.id,
                    opt.id
                );
            }
        }

        // Test applying a policy-enacting decision flips opposite poles cleanly
        let mut test_nation = sample.clone();
        assert!(game::policies::enact_policy(
            &data.policies,
            &mut test_nation.policies,
            "compulsory_voting"
        ));
        assert!(test_nation.policies.contains(&"compulsory_voting".to_string()));
        assert!(game::policies::enact_policy(
            &data.policies,
            &mut test_nation.policies,
            "voluntary_voting"
        ));
        assert!(test_nation.policies.contains(&"voluntary_voting".to_string()));
        assert!(!test_nation.policies.contains(&"compulsory_voting".to_string()));
        assert_no_floats(&test_nation.to_atproto_payload());
    }

    #[test]
    fn two_hour_issue_cadence_grants_correctly() {
        let data = GameData::load(Path::new("data")).expect("load data/");
        let db = Db::open(Path::new(":memory:")).expect("in-memory db");
        let cfg = Config::from_env();
        assert_eq!(cfg.issue_interval_secs, 7200);
        let state = AppState {
            oauth: AtprotoOAuthClient::new(cfg.clone()),
            config: cfg,
            db,
            data,
        };
        let did = "did:plc:testtimer";
        let s1 = routes::sync_issue_schedule(&state, did);
        assert_eq!(s1.active_count, 2);
        assert!(s1.secs_until_next.unwrap() > 7100);

        let four_hours_ago = chrono::Utc::now().timestamp() - (7200 * 2 + 10);
        state.db.set_issue_schedule(did, four_hours_ago).unwrap();
        let s2 = routes::sync_issue_schedule(&state, did);
        assert_eq!(s2.active_count, 4);
        assert!(s2.secs_until_next.unwrap() <= 7200);

        let six_hours_ago = chrono::Utc::now().timestamp() - (7200 * 3);
        state.db.set_issue_schedule(did, six_hours_ago).unwrap();
        let s3 = routes::sync_issue_schedule(&state, did);
        assert_eq!(s3.active_count, 5);
        assert!(s3.secs_until_next.is_none());
    }

    #[test]
    fn mobius_dimensions_and_views_render_cleanly() {
        let data = GameData::load(Path::new("data")).expect("load data/");
        let db = Db::open(Path::new(":memory:")).expect("in-memory db");
        seed_demo_nations_if_empty(&db, &data);
        let nations = db.list_nations().expect("list nations");
        let first = &nations[0];

        let report = game::dimensions::analyze_nation_dimensions(first, &nations, &data);
        assert!(report.effective_dimensions >= 1.0);
        assert!(report.nearest_neighbor.is_some());
        let manifold = game::dimensions::project_world_manifold(&nations, Some(&first.did), &data);

        let ctx = views::PageCtx {
            title: "Test",
            active_nav: "home",
            base_path: "/simclusterstates",
            session: None,
            has_nation: false,
            data: &data,
            total_nations: nations.len(),
            issue_timer: None,
            notice: None,
            error: None,
        };
        let prof_html = views::render_nation_profile(
            &ctx,
            first,
            "dimensions",
            &std::collections::HashMap::new(),
            nations.len(),
            &[],
            &report,
            &manifold,
            false,
        );
        assert!(prof_html.contains("Minor Mobius"));
        assert!(prof_html.contains("Kikibouba"));
        assert!(prof_html.contains(r#"href="/simclusterstates/static/style.css""#));
        assert!(prof_html.contains(r#"href="/simclusterstates/dimensions""#));
        assert!(!prof_html.contains(r#"href="/dimensions""#));

        let pol_html = views::render_policies_compendium(&ctx, &nations, "");
        assert!(pol_html.contains("Compulsory Voting"));
        assert!(pol_html.contains("Mobius 4D Hyperpipe Zoning"));

        let dim_html = views::render_dimensions_lab(&ctx, first, &report, &nations, &manifold);
        assert!(dim_html.contains("minormobius"));
    }

    #[tokio::test]
    async fn subpath_confidential_oauth_and_csrf_end_to_end() {
        let data = GameData::load(Path::new("data")).expect("load data/");
        let db = Db::open(Path::new(":memory:")).expect("in-memory db");
        seed_demo_nations_if_empty(&db, &data);
        let cfg = Config {
            bind_host: "127.0.0.1".into(),
            port: 0,
            db_path: PathBuf::from(":memory:"),
            data_dir: PathBuf::from("data"),
            public_url: Some("https://eriskii.net/simclusterstates".into()),
            issue_interval_secs: 7200,
            max_queued_issues: 5,
            allow_instant_draw: false,
        };
        assert_eq!(cfg.base_path(), "/simclusterstates");
        assert_eq!(cfg.expected_origin(), "https://eriskii.net");
        assert_eq!(cfg.cookie_path(), "/simclusterstates");

        let oauth = AtprotoOAuthClient::new(cfg.clone());
        let state = Arc::new(AppState {
            config: cfg,
            db,
            oauth,
            data,
        });
        let app = build_router(state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind ephemeral port");
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();

        // 1. Subpath root works both with and without trailing slash
        for url in [
            format!("http://{addr}/simclusterstates"),
            format!("http://{addr}/simclusterstates/"),
        ] {
            let resp = http.get(&url).send().await.unwrap();
            assert_eq!(resp.status(), 200, "failed on {url}");
            assert_eq!(resp.headers().get("x-frame-options").unwrap(), "DENY");
            assert_eq!(resp.headers().get("x-content-type-options").unwrap(), "nosniff");
            assert!(resp.headers().get("strict-transport-security").is_some());
            let body = resp.text().await.unwrap();
            assert!(body.contains(r#"href="/simclusterstates/static/style.css""#));
            assert!(body.contains(r#"action="/simclusterstates/oauth/start""#));
            assert!(!body.contains(r#"action="/oauth/start""#));
        }

        // 1b. Static assets work under subpath
        let css_resp = http
            .get(format!("http://{addr}/simclusterstates/static/style.css"))
            .send()
            .await
            .unwrap();
        assert_eq!(css_resp.status(), 200);
        assert!(css_resp.text().await.unwrap().contains(".ns-topbar"));

        // 2. OAuth client metadata advertises subpath + confidential private_key_jwt + jwks_uri
        let meta_resp = http
            .get(format!("http://{addr}/simclusterstates/oauth/client-metadata.json"))
            .send()
            .await
            .unwrap();
        assert_eq!(meta_resp.status(), 200);
        let meta: serde_json::Value = meta_resp.json().await.unwrap();
        assert_eq!(
            meta["client_id"],
            "https://eriskii.net/simclusterstates/oauth/client-metadata.json"
        );
        assert_eq!(
            meta["jwks_uri"],
            "https://eriskii.net/simclusterstates/oauth/jwks.json"
        );
        assert_eq!(
            meta["redirect_uris"][0],
            "https://eriskii.net/simclusterstates/oauth/callback"
        );
        assert_eq!(meta["token_endpoint_auth_method"], "private_key_jwt");
        assert_eq!(meta["token_endpoint_auth_signing_alg"], "ES256");

        // 3. OAuth JWKS serves valid public ES256 key only
        let jwks_resp = http
            .get(format!("http://{addr}/simclusterstates/oauth/jwks.json"))
            .send()
            .await
            .unwrap();
        assert_eq!(jwks_resp.status(), 200);
        let jwks: serde_json::Value = jwks_resp.json().await.unwrap();
        assert_eq!(jwks["keys"].as_array().unwrap().len(), 1);
        assert_eq!(jwks["keys"][0]["alg"], "ES256");
        assert!(jwks["keys"][0].get("d").is_none());

        // 4. CSRF middleware rejects cross-origin POST and missing-origin POST in HTTPS mode
        let bad_post = http
            .post(format!("http://{addr}/simclusterstates/logout"))
            .header("Origin", "https://evil.example")
            .send()
            .await
            .unwrap();
        assert_eq!(bad_post.status(), 403);

        let no_origin_post = http
            .post(format!("http://{addr}/simclusterstates/logout"))
            .send()
            .await
            .unwrap();
        assert_eq!(no_origin_post.status(), 403);

        // 5. Same-origin POST succeeds, sets Secure cookie scoped to /simclusterstates, and redirects under subpath
        let ok_post = http
            .post(format!("http://{addr}/simclusterstates/logout"))
            .header("Origin", "https://eriskii.net")
            .send()
            .await
            .unwrap();
        assert_eq!(ok_post.status(), 303);
        let loc = ok_post.headers().get("location").unwrap().to_str().unwrap();
        assert!(
            loc.starts_with("/simclusterstates/?notice="),
            "unexpected redirect location: {loc}"
        );
        let set_cookie = ok_post
            .headers()
            .get("set-cookie")
            .unwrap()
            .to_str()
            .unwrap();
        assert!(set_cookie.contains("Path=/simclusterstates"));
        assert!(set_cookie.contains("HttpOnly"));
        assert!(set_cookie.contains("SameSite=Lax"));
        assert!(set_cookie.contains("Secure"));

        srv.abort();
    }
}
