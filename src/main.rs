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
        "Loaded {} stats ({} NationStates, {} Simcluster) and {} issues",
        data.stats.len(),
        data.official_stat_count(),
        data.simcluster_stat_count(),
        data.issues.len()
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
        assert!(
            data.stats.len() >= 80,
            "expected >= 80 stats (50 NS + 36 simcluster), got {}",
            data.stats.len()
        );
        assert!(
            data.simcluster_stat_count() >= 30,
            "expected >= 30 simcluster stats, got {}",
            data.simcluster_stat_count()
        );
        assert!(
            data.issues.len() >= 300,
            "expected >= 300 issues, got {}",
            data.issues.len()
        );

        let db = Db::open(Path::new(":memory:")).expect("in-memory db");
        seed_demo_nations_if_empty(&db, &data);
        let nations = db.list_nations().expect("list nations");
        assert!(!nations.is_empty());

        // Assert every nation's ATProto record payload is strictly integer-only (no floats!)
        for n in &nations {
            assert_no_floats(&n.to_atproto_payload());
        }

        // Assert EVERY issue has a unique title, references valid stat IDs, and renders cleanly with zero unexpanded macros
        let mut seen_titles = std::collections::HashSet::new();
        let sample = &nations[0];
        for issue in &data.issues {
            assert!(
                seen_titles.insert(issue.title.trim().to_lowercase()),
                "duplicate issue title: {}",
                issue.title
            );
            assert!(
                issue.options.len() >= 2,
                "issue {} needs >= 2 options",
                issue.id
            );
            for opt in &issue.options {
                assert!(
                    !opt.effects.is_empty(),
                    "issue {} option {} has empty effects",
                    issue.id,
                    opt.id
                );
                for stat_id in opt.effects.keys() {
                    assert!(
                        data.stat(stat_id).is_some(),
                        "issue {} option {} references unknown stat '{}'",
                        issue.id,
                        opt.id,
                        stat_id
                    );
                }
            }
            let rendered = game::issues::render_issue(issue, sample, 999, &data);
            assert!(
                !rendered.title.contains("@@") && !rendered.summary.contains("@@"),
                "unexpanded macro in issue {}: {} / {}",
                issue.id,
                rendered.title,
                rendered.summary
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

        // Verify determinism and re-rolling of issue macro rendering
        let first_issue = &data.issues[0];
        let r1 = game::issues::render_issue(first_issue, sample, 42, &data);
        let r2 = game::issues::render_issue(first_issue, sample, 42, &data);
        assert_eq!(r1.summary, r2.summary);
        assert_eq!(r1.options[0].advisor, r2.options[0].advisor);

        // Verify applying a decision updates stats, increments issues_answered, grows pop, and stays float-free
        let mut mutable_nation = sample.clone();
        let before_pop = mutable_nation.population;
        let deltas = game::issues::apply_decision(&mut mutable_nation, &r1.options[0], "2026-12-03T19:00:00Z");
        assert!(!deltas.is_empty());
        assert_eq!(mutable_nation.issues_answered, sample.issues_answered + 1);
        assert!(mutable_nation.population > before_pop);
        assert_no_floats(&mutable_nation.to_atproto_payload());
        db.upsert_nation(&mutable_nation).expect("upsert updated nation");
        let reloaded = db.get_nation(&mutable_nation.did).unwrap().unwrap();
        assert_eq!(reloaded.issues_answered, mutable_nation.issues_answered);
    }

    #[test]
    fn starter_quiz_produces_varied_classifications_and_valid_ranges() {
        let data = GameData::load(Path::new("data")).expect("load data/");
        let mut agree_all = std::collections::BTreeMap::new();
        let mut disagree_all = std::collections::BTreeMap::new();
        for q in game::stats::STARTER_QUIZ {
            agree_all.insert(q.id.to_string(), 1);
            disagree_all.insert(q.id.to_string(), -1);
        }
        let s_pos = game::stats::compute_initial_stats(&data.stats, &agree_all);
        let s_neg = game::stats::compute_initial_stats(&data.stats, &disagree_all);
        for v in s_pos.values().chain(s_neg.values()) {
            assert!((0..=1000).contains(v), "stat out of 0..=1000 range: {v}");
        }
        assert_ne!(
            game::classification::classify_nation(&s_pos),
            game::classification::classify_nation(&s_neg)
        );
    }

    #[test]
    fn views_and_oauth_metadata_render_cleanly() {
        let cfg = Config::from_env();
        let meta = cfg.client_metadata_json();
        assert_eq!(meta["dpop_bound_access_tokens"], true);
        assert!(cfg.client_id().starts_with("http://localhost?redirect_uri="));

        let data = GameData::load(Path::new("data")).expect("load data/");
        let db = Db::open(Path::new(":memory:")).expect("in-memory db");
        seed_demo_nations_if_empty(&db, &data);
        let nations = db.list_nations().expect("list nations");

        let ctx = views::PageCtx {
            title: "Test",
            active_nav: "home",
            session: None,
            has_nation: false,
            data: &data,
            total_nations: nations.len(),
            notice: None,
            error: None,
        };
        let home_html = views::render_home(&ctx, &nations, None);
        assert!(home_html.contains("sim(cluster)states"));
        assert!(home_html.contains("330"));

        let browse_html = views::render_browse(&ctx, &nations, "", "", "vagueposting_frontier", &[]);
        assert!(browse_html.contains("Browse Nations"));

        let stat = data.stat("vagueposting_frontier").expect("simcluster stat");
        let census_html = views::render_census(&ctx, stat, &nations);
        assert!(census_html.contains("World Census: Vagueposting Frontier"));

        let report_md = std::fs::read_to_string("docs/simcluster-cultural-report.md").expect("report");
        let report_html = views::render_cultural_report(&ctx, &report_md);
        assert!(report_html.contains("Ethnographic"));
    }
}
