mod config;
mod db;
mod game;
mod oauth;
mod routes;
mod views;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post};
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

use crate::config::Config;
use crate::db::Db;
use crate::game::GameData;
use crate::oauth::AtprotoOAuthClient;
use crate::routes::{AppState, seed_demo_nations_if_empty};

pub fn build_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", get(routes::home))
        .route("/login", get(routes::login_page))
        .route("/oauth/start", post(routes::oauth_start))
        .route("/oauth/callback", get(routes::oauth_callback))
        .route("/oauth/client-metadata.json", get(routes::oauth_client_metadata))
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
        .nest_service("/static", ServeDir::new("static"))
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

    let oauth = AtprotoOAuthClient::new(config.clone());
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
    use std::path::Path;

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
        // First sync grants 2 welcome issues (1 classic + 1 simcluster)
        let s1 = routes::sync_issue_schedule(&state, did);
        assert_eq!(s1.active_count, 2);
        assert!(s1.secs_until_next.unwrap() > 7100);

        // Simulate 4 hours + 10 seconds passing -> should grant +2 more issues (total 4)!
        let four_hours_ago = chrono::Utc::now().timestamp() - (7200 * 2 + 10);
        state.db.set_issue_schedule(did, four_hours_ago).unwrap();
        let s2 = routes::sync_issue_schedule(&state, did);
        assert_eq!(s2.active_count, 4);
        assert!(s2.secs_until_next.unwrap() <= 7200);

        // Simulate 6 more hours -> caps strictly at 5 (desk full -> None countdown)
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

        let pol_html = views::render_policies_compendium(&ctx, &nations, "");
        assert!(pol_html.contains("Compulsory Voting"));
        assert!(pol_html.contains("Mobius 4D Hyperpipe Zoning"));

        let dim_html = views::render_dimensions_lab(&ctx, first, &report, &nations, &manifold);
        assert!(dim_html.contains("minormobius"));
    }
}
