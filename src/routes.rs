use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use axum::extract::{Form, Path, Query, State};
use axum::http::header::{CACHE_CONTROL, COOKIE, SET_COOKIE};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::Json;
use chrono::Utc;
use rand::Rng;
use serde::Deserialize;

use crate::config::Config;
use crate::db::{ActiveIssueRow, Db, NationRecord, Session};
use crate::game::GameData;
use crate::game::classification::classify_nation;
use crate::game::dimensions::{analyze_nation_dimensions, project_world_manifold};
use crate::game::flags::{FlagSpec, render_flag_svg, sanitize_hex};
use crate::game::issues::{apply_decision, render_issue};
use crate::game::policies::{enact_policy, sync_threshold_policies};
use crate::game::stats::compute_initial_stats;
use crate::oauth::AtprotoOAuthClient;
use crate::views::{
    IssueTimerStatus, PageCtx, render_browse, render_census, render_codex, render_cultural_report,
    render_dimensions_lab, render_found_form, render_home, render_issue_detail,
    render_issue_result, render_issues_inbox, render_login, render_nation_profile,
    render_policies_compendium,
};

fn enc(s: impl AsRef<str>) -> String {
    urlencoding::encode(s.as_ref()).into_owned()
}

pub const SESSION_COOKIE: &str = "scs_session";

fn app_redirect(config: &Config, path: &str) -> Redirect {
    Redirect::to(&config.url_path(path))
}

fn session_cookie_header(config: &Config, value: &str, max_age: i64) -> String {
    let secure_attr = if config.is_loopback() { "" } else { "; Secure" };
    format!(
        "{SESSION_COOKIE}={value}; Path={}; HttpOnly; SameSite=Lax{secure_attr}; Max-Age={max_age}",
        config.cookie_path()
    )
}

pub struct AppState {
    pub config: Config,
    pub db: Db,
    pub oauth: AtprotoOAuthClient,
    pub data: GameData,
}

fn extract_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        let mut kv = part.trim().splitn(2, '=');
        let k = kv.next()?.trim();
        let v = kv.next()?.trim();
        if k == name && !v.is_empty() {
            return Some(v.to_string());
        }
    }
    None
}

fn current_session(state: &AppState, headers: &HeaderMap) -> Option<Session> {
    let sid = extract_cookie(headers, SESSION_COOKIE)?;
    state.db.get_session(&sid).ok().flatten()
}

fn compute_ranks(
    nations: &[NationRecord],
    data: &GameData,
    target_did: &str,
) -> HashMap<String, usize> {
    let mut ranks = HashMap::new();
    for s in &data.stats {
        let target_val = nations
            .iter()
            .find(|n| n.did == target_did)
            .map(|n| n.stat(&s.id))
            .unwrap_or(500);
        let higher = nations.iter().filter(|n| n.stat(&s.id) > target_val).count();
        ranks.insert(s.id.clone(), higher + 1);
    }
    ranks
}

fn pick_one_issue(
    state: &AppState,
    did: &str,
    prefer_origin: Option<&str>,
) -> Option<ActiveIssueRow> {
    if state.data.issues.is_empty() {
        return None;
    }
    let active_ids: BTreeSet<String> = state
        .db
        .list_active_issues(did)
        .unwrap_or_default()
        .into_iter()
        .map(|r| r.issue_id)
        .collect();
    let answered: BTreeSet<String> = state
        .db
        .list_answered_issue_ids(did)
        .unwrap_or_default()
        .into_iter()
        .collect();

    let mut pool: Vec<&str> = state
        .data
        .issues
        .iter()
        .filter(|i| !active_ids.contains(&i.id) && !answered.contains(&i.id))
        .filter(|i| match prefer_origin {
            Some(orig) => i.origin == orig,
            None => true,
        })
        .map(|i| i.id.as_str())
        .collect();

    if pool.is_empty() {
        pool = state
            .data
            .issues
            .iter()
            .filter(|i| !active_ids.contains(&i.id) && !answered.contains(&i.id))
            .map(|i| i.id.as_str())
            .collect();
    }
    if pool.is_empty() {
        pool = state
            .data
            .issues
            .iter()
            .filter(|i| !active_ids.contains(&i.id))
            .map(|i| i.id.as_str())
            .collect();
    }
    if pool.is_empty() {
        return None;
    }

    let mut rng = rand::thread_rng();
    let chosen = pool[rng.gen_range(0..pool.len())];
    let row = ActiveIssueRow {
        did: did.to_string(),
        issue_id: chosen.to_string(),
        seed: rng.r#gen::<u64>(),
        created_at: Utc::now().to_rfc3339(),
    };
    let _ = state.db.add_active_issue(&row);
    Some(row)
}

/// Enforce the server-backed 2-hour issue cadence (1 issue per `issue_interval_secs`, max `max_queued_issues`).
/// Newly founded nations receive 2 immediate welcome issues (1 Classic NS + 1 Simcluster) so players can play right away.
pub fn sync_issue_schedule(state: &AppState, did: &str) -> IssueTimerStatus {
    let now = Utc::now().timestamp();
    let interval = state.config.issue_interval_secs;
    let max_q = state.config.max_queued_issues;

    let mut active = state.db.list_active_issues(did).unwrap_or_default();

    let last_granted = match state.db.get_issue_schedule(did).ok().flatten() {
        Some(ts) => ts,
        None => {
            // Brand new schedule: grant 1 Classic NS issue + 1 Simcluster issue immediately!
            if active.len() < 2 {
                let _ = pick_one_issue(state, did, Some("classic_nationstates"));
                let _ = pick_one_issue(state, did, Some("simcluster"));
                active = state.db.list_active_issues(did).unwrap_or_default();
            }
            let _ = state.db.set_issue_schedule(did, now);
            now
        }
    };

    if active.len() >= max_q {
        // Pause timer while desk is full
        let _ = state.db.set_issue_schedule(did, now);
        return IssueTimerStatus {
            active_count: active.len(),
            max_queued: max_q,
            secs_until_next: None,
            interval_secs: interval,
        };
    }

    let elapsed = (now - last_granted).max(0);
    let mut updated_last = last_granted;
    if elapsed >= interval {
        let grants = ((elapsed / interval) as usize).min(max_q - active.len());
        let mut classic_cnt = active
            .iter()
            .filter(|a| {
                state
                    .data
                    .issue(&a.issue_id)
                    .map(|d| d.origin == "classic_nationstates")
                    .unwrap_or(false)
            })
            .count();
        for _ in 0..grants {
            // Balance Classic NationStates & Simcluster issues naturally
            let prefer = if classic_cnt * 2 <= active.len() {
                classic_cnt += 1;
                Some("classic_nationstates")
            } else {
                Some("simcluster")
            };
            if let Some(row) = pick_one_issue(state, did, prefer) {
                active.push(row);
            }
        }
        updated_last = if active.len() >= max_q {
            now
        } else {
            last_granted + (grants as i64) * interval
        };
        let _ = state.db.set_issue_schedule(did, updated_last);
    }

    let secs_until_next = if active.len() >= max_q {
        None
    } else {
        Some((interval - (now - updated_last)).max(0))
    };

    IssueTimerStatus {
        active_count: active.len(),
        max_queued: max_q,
        secs_until_next,
        interval_secs: interval,
    }
}

fn session_timer(state: &AppState, session: Option<&Session>, has_nation: bool) -> Option<IssueTimerStatus> {
    if has_nation {
        session.map(|s| sync_issue_schedule(state, &s.did))
    } else {
        None
    }
}

#[derive(Deserialize, Default)]
pub struct FlashQuery {
    pub notice: Option<String>,
    pub error: Option<String>,
    pub tab: Option<String>,
}

pub async fn home(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(flash): Query<FlashQuery>,
) -> Html<String> {
    let session = current_session(&state, &headers);
    let my_nation = session
        .as_ref()
        .and_then(|s| state.db.get_nation(&s.did).ok().flatten());
    let nations = state.db.list_nations().unwrap_or_default();
    let has_nation = my_nation.is_some();
    let timer = session_timer(&state, session.as_ref(), has_nation);
    let bp = state.config.base_path();
    let ctx = PageCtx {
        title: "Home",
        active_nav: "home",
        base_path: &bp,
        session: session.as_ref(),
        has_nation,
        data: &state.data,
        total_nations: nations.len(),
        issue_timer: timer,
        notice: flash.notice.as_deref(),
        error: flash.error.as_deref(),
    };
    Html(render_home(&ctx, &nations, my_nation.as_ref()))
}

pub async fn login_page(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(flash): Query<FlashQuery>,
) -> Html<String> {
    let session = current_session(&state, &headers);
    let has_nation = session
        .as_ref()
        .and_then(|s| state.db.get_nation(&s.did).ok().flatten())
        .is_some();
    let total = state.db.count_nations().unwrap_or(0);
    let timer = session_timer(&state, session.as_ref(), has_nation);
    let bp = state.config.base_path();
    let ctx = PageCtx {
        title: "PDS OAuth Login",
        active_nav: "login",
        base_path: &bp,
        session: session.as_ref(),
        has_nation,
        data: &state.data,
        total_nations: total,
        issue_timer: timer,
        notice: flash.notice.as_deref(),
        error: flash.error.as_deref(),
    };
    Html(render_login(&ctx, &state.config))
}

#[derive(Deserialize)]
pub struct OAuthStartForm {
    pub handle: String,
}

pub async fn oauth_start(
    State(state): State<Arc<AppState>>,
    Form(form): Form<OAuthStartForm>,
) -> Response {
    match state.oauth.start_login(&state.db, &form.handle).await {
        Ok(auth_url) => Redirect::to(&auth_url).into_response(),
        Err(e) => {
            let msg = enc(format!("PDS OAuth initiation failed: {e}"));
            app_redirect(&state.config, &format!("/login?error={msg}")).into_response()
        }
    }
}

#[derive(Deserialize)]
pub struct OAuthCallbackQuery {
    pub state: Option<String>,
    pub code: Option<String>,
    pub iss: Option<String>,
    pub error: Option<String>,
    pub error_description: Option<String>,
}

pub async fn oauth_callback(
    State(state): State<Arc<AppState>>,
    Query(q): Query<OAuthCallbackQuery>,
) -> Response {
    if let Some(err) = q.error {
        let desc = q.error_description.unwrap_or(err);
        let msg = enc(format!("Authorization denied: {desc}"));
        return app_redirect(&state.config, &format!("/login?error={msg}")).into_response();
    }

    let (Some(st), Some(code), Some(iss)) = (q.state, q.code, q.iss) else {
        let msg = urlencoding::encode("Missing OAuth callback parameters (state/code/iss).");
        return app_redirect(&state.config, &format!("/login?error={msg}")).into_response();
    };

    match state
        .oauth
        .complete_callback(&state.db, &st, &code, &iss)
        .await
    {
        Ok(session) => {
            let mut has_nation = state.db.get_nation(&session.did).ok().flatten().is_some();
            if !has_nation {
                if let Ok(Some(mut remote_nation)) =
                    state.oauth.fetch_public_nation(&session.did).await
                {
                    sync_threshold_policies(
                        &state.data.policies,
                        &remote_nation.stats,
                        &mut remote_nation.policies,
                    );
                    let _ = state.db.upsert_nation(&remote_nation);
                    has_nation = true;
                }
            }

            let target = if has_nation {
                format!(
                    "/my-nation?notice={}",
                    enc(format!("Signed in via PDS OAuth as @{}", session.handle))
                )
            } else {
                format!(
                    "/found?notice={}",
                    enc(format!(
                        "Signed in as @{}! Found your nation to publish a record to your PDS.",
                        session.handle
                    ))
                )
            };

            let cookie = session_cookie_header(
                &state.config,
                &session.session_id,
                state.config.session_max_age_secs(),
            );
            let mut headers = HeaderMap::new();
            headers.insert(SET_COOKIE, cookie.parse().unwrap());
            (headers, app_redirect(&state.config, &target)).into_response()
        }
        Err(e) => {
            let msg = enc(format!("OAuth callback failed: {e}"));
            app_redirect(&state.config, &format!("/login?error={msg}")).into_response()
        }
    }
}

pub async fn logout(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Some(sid) = extract_cookie(&headers, SESSION_COOKIE) {
        let _ = state.db.delete_session(&sid);
    }
    let cookie = session_cookie_header(&state.config, "", 0);
    let mut out_headers = HeaderMap::new();
    out_headers.insert(SET_COOKIE, cookie.parse().unwrap());
    (
        out_headers,
        app_redirect(&state.config, "/?notice=Signed%20out%20successfully."),
    )
        .into_response()
}

pub async fn oauth_client_metadata(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    (
        [(CACHE_CONTROL, "public, max-age=300")],
        Json(state.config.client_metadata_json()),
    )
}

pub async fn oauth_jwks(State(state): State<Arc<AppState>>) -> Response {
    match state.oauth.jwks_json(&state.db) {
        Ok(jwks) => ([(CACHE_CONTROL, "public, max-age=300")], Json(jwks)).into_response(),
        Err(e) => {
            tracing::error!("Failed to serialize JWKS: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": "jwks_unavailable"})),
            )
                .into_response()
        }
    }
}

pub async fn found_page(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(flash): Query<FlashQuery>,
) -> Response {
    let Some(session) = current_session(&state, &headers) else {
        return app_redirect(
            &state.config,
            "/login?error=Sign%20in%20with%20your%20PDS%20to%20found%20a%20nation.",
        )
        .into_response();
    };
    let existing = state.db.get_nation(&session.did).ok().flatten();
    let total = state.db.count_nations().unwrap_or(0);
    let has_nation = existing.is_some();
    let timer = session_timer(&state, Some(&session), has_nation);
    let bp = state.config.base_path();
    let ctx = PageCtx {
        title: "Found Your Nation",
        active_nav: "found",
        base_path: &bp,
        session: Some(&session),
        has_nation,
        data: &state.data,
        total_nations: total,
        issue_timer: timer,
        notice: flash.notice.as_deref(),
        error: flash.error.as_deref(),
    };
    Html(render_found_form(&ctx, &session, existing.as_ref())).into_response()
}

pub async fn found_submit(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Form(fields): Form<HashMap<String, String>>,
) -> Response {
    let Some(mut session) = current_session(&state, &headers) else {
        return app_redirect(&state.config, "/login?error=Please%20sign%20in%20first.")
            .into_response();
    };

    let name = fields
        .get("name")
        .map(|s| s.trim())
        .unwrap_or("")
        .to_string();
    if name.is_empty() || name.len() > 64 {
        return app_redirect(
            &state.config,
            "/found?error=Nation%20name%20must%20be%201%E2%80%9364%20characters.",
        )
        .into_response();
    }

    let get_field = |k: &str, default: &str, max_len: usize| -> String {
        let v = fields.get(k).map(|s| s.trim()).unwrap_or("");
        let chosen = if v.is_empty() { default } else { v };
        chosen.chars().take(max_len).collect()
    };

    let pretitle = get_field("pretitle", "The Free Republic of", 64);
    let motto = get_field("motto", "Pacing the Vagueposting Frontier", 160);
    let animal = get_field("animal", "Shoggoth", 48);
    let currency = get_field("currency", "Compute Credit", 48);
    let default_capital = format!("{name} City");
    let capital = get_field("capital", &default_capital, 64);
    let leader = get_field("leader", &session.handle, 64);
    let religion = get_field("religion", "Bayesianism", 64);
    let region = get_field("region", "The Simcluster", 64);

    let flag = FlagSpec {
        pattern: get_field("flag_pattern", "tricolor_h", 32),
        primary: sanitize_hex(
            fields.get("flag_primary").map(|s| s.as_str()).unwrap_or(""),
            "#1f4e36",
        ),
        secondary: sanitize_hex(
            fields.get("flag_secondary").map(|s| s.as_str()).unwrap_or(""),
            "#f4f1e6",
        ),
        accent: sanitize_hex(
            fields.get("flag_accent").map(|s| s.as_str()).unwrap_or(""),
            "#b8860b",
        ),
        emblem: get_field("flag_emblem", "bell_curve", 32),
    };

    let mut quiz_answers = BTreeMap::new();
    for (k, v) in &fields {
        if k.starts_with("q_") {
            if let Ok(parsed) = v.parse::<i32>() {
                quiz_answers.insert(k.clone(), parsed.clamp(-1, 1));
            }
        }
    }

    let existing = state.db.get_nation(&session.did).ok().flatten();
    let now = Utc::now().to_rfc3339();
    let stats = compute_initial_stats(&state.data.stats, &quiz_answers);
    let classification = classify_nation(&stats);
    let mut policies = existing
        .as_ref()
        .map(|e| e.policies.clone())
        .unwrap_or_default();
    sync_threshold_policies(&state.data.policies, &stats, &mut policies);

    let mut nation = NationRecord {
        did: session.did.clone(),
        handle: session.handle.clone(),
        pds_url: session.pds_url.clone(),
        at_uri: format!("at://{}/net.simclusterstates.nation/self", session.did),
        cid: None,
        name,
        pretitle,
        motto,
        currency,
        animal,
        capital,
        leader,
        religion,
        region,
        classification,
        population: existing.as_ref().map(|e| e.population).unwrap_or(5_000_000),
        issues_answered: existing.as_ref().map(|e| e.issues_answered).unwrap_or(0),
        flag,
        stats,
        policies,
        recent_headlines: existing
            .as_ref()
            .map(|e| e.recent_headlines.clone())
            .unwrap_or_else(|| {
                vec!["the nation was formally chartered on its sovereign ATProto PDS".to_string()]
            }),
        is_demo: false,
        created_at: existing
            .as_ref()
            .map(|e| e.created_at.clone())
            .unwrap_or_else(|| now.clone()),
        updated_at: now,
    };

    let write_res = state
        .oauth
        .put_nation_record(&state.db, &mut session, &nation)
        .await;
    match write_res {
        Ok(rec) => {
            nation.at_uri = rec.uri;
            nation.cid = Some(rec.cid);
            if let Err(e) = state.db.upsert_nation(&nation) {
                let msg = enc(format!(
                    "Record written to PDS, but local index failed: {e}"
                ));
                return app_redirect(&state.config, &format!("/found?error={msg}")).into_response();
            }

            let mut notice = format!(
                "Published {} to your PDS ({})!",
                nation.full_title(),
                nation.at_uri
            );
            if fields.get("announce_bsky").map(|s| s.as_str()) == Some("1") {
                let post_text = format!(
                    "Founded {} in sim(cluster)states!\n\n\"{}\" — a {} in {}.\n\nRecord: {}",
                    nation.full_title(),
                    nation.motto,
                    nation.classification,
                    nation.region,
                    nation.at_uri
                );
                match state
                    .oauth
                    .create_bsky_post(&state.db, &mut session, &post_text)
                    .await
                {
                    Ok(_) => notice.push_str(" Also announced on Bluesky."),
                    Err(e) => notice.push_str(&format!(" (Bluesky post skipped: {e})")),
                }
            }

            // Initialize 2-hour schedule (grants 2 immediate welcome issues!)
            let _ = sync_issue_schedule(&state, &nation.did);
            app_redirect(&state.config, &format!("/my-nation?notice={}", enc(&notice)))
                .into_response()
        }
        Err(e) => {
            let msg = enc(format!("Failed to write record to PDS: {e}"));
            app_redirect(&state.config, &format!("/found?error={msg}")).into_response()
        }
    }
}

pub async fn my_nation(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(flash): Query<FlashQuery>,
) -> Response {
    let Some(session) = current_session(&state, &headers) else {
        return app_redirect(&state.config, "/login").into_response();
    };
    let Some(nation) = state.db.get_nation(&session.did).ok().flatten() else {
        return app_redirect(&state.config, "/found").into_response();
    };
    let all_nations = state.db.list_nations().unwrap_or_default();
    let ranks = compute_ranks(&all_nations, &state.data, &nation.did);
    let decisions = state.db.list_decisions(&nation.did, 15).unwrap_or_default();
    let mobius = analyze_nation_dimensions(&nation, &all_nations, &state.data);
    let manifold = project_world_manifold(&all_nations, Some(&nation.did), &state.data);
    let active_tab = flash.tab.as_deref().unwrap_or("overview");
    let timer = Some(sync_issue_schedule(&state, &nation.did));
    let bp = state.config.base_path();
    let ctx = PageCtx {
        title: &nation.full_title(),
        active_nav: "my_nation",
        base_path: &bp,
        session: Some(&session),
        has_nation: true,
        data: &state.data,
        total_nations: all_nations.len(),
        issue_timer: timer,
        notice: flash.notice.as_deref(),
        error: flash.error.as_deref(),
    };
    Html(render_nation_profile(
        &ctx,
        &nation,
        active_tab,
        &ranks,
        all_nations.len(),
        &decisions,
        &mobius,
        &manifold,
        true,
    ))
    .into_response()
}

pub async fn my_nation_resync(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Response {
    let Some(mut session) = current_session(&state, &headers) else {
        return app_redirect(&state.config, "/login").into_response();
    };
    let Some(mut nation) = state.db.get_nation(&session.did).ok().flatten() else {
        return app_redirect(&state.config, "/found").into_response();
    };
    nation.updated_at = Utc::now().to_rfc3339();
    match state
        .oauth
        .put_nation_record(&state.db, &mut session, &nation)
        .await
    {
        Ok(res) => {
            nation.at_uri = res.uri;
            nation.cid = Some(res.cid);
            let _ = state.db.upsert_nation(&nation);
            app_redirect(
                &state.config,
                "/my-nation?notice=Re-published%20nation%20record%20to%20your%20PDS.",
            )
            .into_response()
        }
        Err(e) => app_redirect(
            &state.config,
            &format!("/my-nation?error={}", enc(format!("PDS sync failed: {e}"))),
        )
        .into_response(),
    }
}

pub async fn view_nation(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(did): Path<String>,
    Query(flash): Query<FlashQuery>,
) -> Response {
    let session = current_session(&state, &headers);
    let has_nation = session
        .as_ref()
        .and_then(|s| state.db.get_nation(&s.did).ok().flatten())
        .is_some();

    let Some(nation) = state.db.get_nation(&did).ok().flatten() else {
        return (StatusCode::NOT_FOUND, "Nation not found").into_response();
    };
    let all_nations = state.db.list_nations().unwrap_or_default();
    let ranks = compute_ranks(&all_nations, &state.data, &nation.did);
    let decisions = state.db.list_decisions(&nation.did, 15).unwrap_or_default();
    let mobius = analyze_nation_dimensions(&nation, &all_nations, &state.data);
    let manifold = project_world_manifold(&all_nations, Some(&nation.did), &state.data);
    let is_owner = session.as_ref().map(|s| s.did == nation.did).unwrap_or(false);
    let active_tab = flash.tab.as_deref().unwrap_or("overview");
    let timer = session_timer(&state, session.as_ref(), has_nation);
    let title = nation.full_title();
    let bp = state.config.base_path();
    let ctx = PageCtx {
        title: &title,
        active_nav: if is_owner { "my_nation" } else { "browse" },
        base_path: &bp,
        session: session.as_ref(),
        has_nation,
        data: &state.data,
        total_nations: all_nations.len(),
        issue_timer: timer,
        notice: flash.notice.as_deref(),
        error: flash.error.as_deref(),
    };
    Html(render_nation_profile(
        &ctx,
        &nation,
        active_tab,
        &ranks,
        all_nations.len(),
        &decisions,
        &mobius,
        &manifold,
        is_owner,
    ))
    .into_response()
}

#[derive(Deserialize, Default)]
pub struct BrowseQuery {
    pub q: Option<String>,
    pub region: Option<String>,
    pub stat: Option<String>,
    pub notice: Option<String>,
    pub error: Option<String>,
}

pub async fn browse_nations(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<BrowseQuery>,
) -> Html<String> {
    let session = current_session(&state, &headers);
    let has_nation = session
        .as_ref()
        .and_then(|s| state.db.get_nation(&s.did).ok().flatten())
        .is_some();

    let all = state.db.list_nations().unwrap_or_default();
    let regions: Vec<String> = all
        .iter()
        .map(|n| n.region.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let query_str = q.q.as_deref().unwrap_or("").trim();
    let query_lc = query_str.to_lowercase();
    let region_filter = q.region.as_deref().unwrap_or("").trim();
    let sort_stat = q.stat.as_deref().unwrap_or("").trim();

    let mut filtered: Vec<NationRecord> = all
        .iter()
        .filter(|n| {
            if !region_filter.is_empty() && n.region != region_filter {
                return false;
            }
            if !query_lc.is_empty() {
                let hay = format!(
                    "{} {} {} {} {}",
                    n.full_title(),
                    n.handle,
                    n.motto,
                    n.classification,
                    n.region
                )
                .to_lowercase();
                if !hay.contains(&query_lc) {
                    return false;
                }
            }
            true
        })
        .cloned()
        .collect();

    if !sort_stat.is_empty() {
        filtered.sort_by(|a, b| b.stat(sort_stat).cmp(&a.stat(sort_stat)));
    }

    let timer = session_timer(&state, session.as_ref(), has_nation);
    let bp = state.config.base_path();
    let ctx = PageCtx {
        title: "Browse Nations",
        active_nav: "browse",
        base_path: &bp,
        session: session.as_ref(),
        has_nation,
        data: &state.data,
        total_nations: all.len(),
        issue_timer: timer,
        notice: q.notice.as_deref(),
        error: q.error.as_deref(),
    };
    Html(render_browse(
        &ctx,
        &filtered,
        query_str,
        region_filter,
        sort_stat,
        &regions,
    ))
}

#[derive(Deserialize)]
pub struct SyncActorForm {
    pub actor: String,
}

pub async fn browse_sync(
    State(state): State<Arc<AppState>>,
    Form(form): Form<SyncActorForm>,
) -> Response {
    match state.oauth.fetch_public_nation(&form.actor).await {
        Ok(Some(mut nation)) => {
            sync_threshold_policies(&state.data.policies, &nation.stats, &mut nation.policies);
            let _ = state.db.upsert_nation(&nation);
            let msg = enc(format!(
                "Synced {} (@{}) directly from {}",
                nation.full_title(),
                nation.handle,
                nation.pds_url
            ));
            app_redirect(&state.config, &format!("/nation/{}?notice={msg}", enc(&nation.did)))
                .into_response()
        }
        Ok(None) => {
            let msg = enc(format!(
                "No net.simclusterstates.nation record found on PDS for '{}'.",
                form.actor.trim()
            ));
            app_redirect(&state.config, &format!("/browse?error={msg}")).into_response()
        }
        Err(e) => {
            let msg = enc(format!("PDS lookup failed: {e}"));
            app_redirect(&state.config, &format!("/browse?error={msg}")).into_response()
        }
    }
}

pub async fn census_default(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let first = state
        .data
        .stats
        .first()
        .map(|s| s.id.clone())
        .unwrap_or_else(|| "civil_rights".to_string());
    census_stat(State(state), headers, Path(first)).await
}

pub async fn census_stat(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(stat_id): Path<String>,
) -> Response {
    let Some(stat_def) = state.data.stat(&stat_id) else {
        return (StatusCode::NOT_FOUND, "Unknown stat scale").into_response();
    };
    let session = current_session(&state, &headers);
    let has_nation = session
        .as_ref()
        .and_then(|s| state.db.get_nation(&s.did).ok().flatten())
        .is_some();

    let mut nations = state.db.list_nations().unwrap_or_default();
    nations.sort_by(|a, b| b.stat(&stat_def.id).cmp(&a.stat(&stat_def.id)));

    let timer = session_timer(&state, session.as_ref(), has_nation);
    let title = format!("World Census: {}", stat_def.name);
    let bp = state.config.base_path();
    let ctx = PageCtx {
        title: &title,
        active_nav: "census",
        base_path: &bp,
        session: session.as_ref(),
        has_nation,
        data: &state.data,
        total_nations: nations.len(),
        issue_timer: timer,
        notice: None,
        error: None,
    };
    Html(render_census(&ctx, stat_def, &nations)).into_response()
}

#[derive(Deserialize, Default)]
pub struct PolicyFilterQuery {
    pub category: Option<String>,
}

pub async fn policies_page(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<PolicyFilterQuery>,
) -> Html<String> {
    let session = current_session(&state, &headers);
    let has_nation = session
        .as_ref()
        .and_then(|s| state.db.get_nation(&s.did).ok().flatten())
        .is_some();
    let all = state.db.list_nations().unwrap_or_default();
    let timer = session_timer(&state, session.as_ref(), has_nation);
    let bp = state.config.base_path();
    let ctx = PageCtx {
        title: "National Policies",
        active_nav: "policies",
        base_path: &bp,
        session: session.as_ref(),
        has_nation,
        data: &state.data,
        total_nations: all.len(),
        issue_timer: timer,
        notice: None,
        error: None,
    };
    let cat = q.category.as_deref().unwrap_or("").trim();
    Html(render_policies_compendium(&ctx, &all, cat))
}

pub async fn dimensions_page(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Html<String> {
    let session = current_session(&state, &headers);
    let my_nation = session
        .as_ref()
        .and_then(|s| state.db.get_nation(&s.did).ok().flatten());
    let has_nation = my_nation.is_some();
    let all = state.db.list_nations().unwrap_or_default();
    let featured = my_nation
        .or_else(|| all.first().cloned())
        .unwrap_or_else(|| sample_preview_nation(&state.data));
    let report = analyze_nation_dimensions(&featured, &all, &state.data);
    let manifold = project_world_manifold(&all, Some(&featured.did), &state.data);
    let timer = session_timer(&state, session.as_ref(), has_nation);
    let bp = state.config.base_path();
    let ctx = PageCtx {
        title: "4D Mobius Dimensionality Lab",
        active_nav: "dimensions",
        base_path: &bp,
        session: session.as_ref(),
        has_nation,
        data: &state.data,
        total_nations: all.len(),
        issue_timer: timer,
        notice: None,
        error: None,
    };
    Html(render_dimensions_lab(&ctx, &featured, &report, &all, &manifold))
}

pub async fn issues_inbox(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(flash): Query<FlashQuery>,
) -> Response {
    let Some(session) = current_session(&state, &headers) else {
        return app_redirect(&state.config, "/login?error=Sign%20in%20to%20answer%20issues.")
            .into_response();
    };
    let Some(nation) = state.db.get_nation(&session.did).ok().flatten() else {
        return app_redirect(&state.config, "/found").into_response();
    };

    let timer = sync_issue_schedule(&state, &nation.did);
    let rows = state.db.list_active_issues(&nation.did).unwrap_or_default();
    let rendered: Vec<_> = rows
        .iter()
        .filter_map(|r| {
            state
                .data
                .issue(&r.issue_id)
                .map(|def| render_issue(def, &nation, r.seed, &state.data))
        })
        .collect();

    let total = state.db.count_nations().unwrap_or(0);
    let bp = state.config.base_path();
    let ctx = PageCtx {
        title: "Issues Desk",
        active_nav: "issues",
        base_path: &bp,
        session: Some(&session),
        has_nation: true,
        data: &state.data,
        total_nations: total,
        issue_timer: Some(timer.clone()),
        notice: flash.notice.as_deref(),
        error: flash.error.as_deref(),
    };
    Html(render_issues_inbox(
        &ctx,
        &nation,
        &rendered,
        &timer,
        state.config.allow_instant_draw,
    ))
    .into_response()
}

pub async fn issues_draw(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let Some(session) = current_session(&state, &headers) else {
        return app_redirect(&state.config, "/login").into_response();
    };
    if !state.config.allow_instant_draw {
        return app_redirect(
            &state.config,
            "/issues?error=Issues%20arrive%20automatically%20every%202%20hours.",
        )
        .into_response();
    }
    let existing = state.db.list_active_issues(&session.did).unwrap_or_default();
    if existing.len() < state.config.max_queued_issues {
        let _ = pick_one_issue(&state, &session.did, None);
    }
    app_redirect(&state.config, "/issues").into_response()
}

pub async fn issue_detail(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(issue_id): Path<String>,
) -> Response {
    let Some(session) = current_session(&state, &headers) else {
        return app_redirect(&state.config, &format!("/codex/{}", enc(&issue_id))).into_response();
    };
    let Some(nation) = state.db.get_nation(&session.did).ok().flatten() else {
        return app_redirect(&state.config, "/found").into_response();
    };
    let Some(def) = state.data.issue(&issue_id) else {
        return (StatusCode::NOT_FOUND, "Issue not found").into_response();
    };

    let timer = sync_issue_schedule(&state, &nation.did);
    let Some(active) = state.db.get_active_issue(&nation.did, &issue_id).ok().flatten() else {
        return app_redirect(&state.config, &format!("/codex/{}", enc(&issue_id))).into_response();
    };

    let rendered = render_issue(def, &nation, active.seed, &state.data);
    let total = state.db.count_nations().unwrap_or(0);
    let bp = state.config.base_path();
    let ctx = PageCtx {
        title: &rendered.title,
        active_nav: "issues",
        base_path: &bp,
        session: Some(&session),
        has_nation: true,
        data: &state.data,
        total_nations: total,
        issue_timer: Some(timer),
        notice: None,
        error: None,
    };
    Html(render_issue_detail(&ctx, &nation, &rendered, true)).into_response()
}

#[derive(Deserialize)]
pub struct ResolveForm {
    pub option_id: String,
}

pub async fn issue_resolve(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(issue_id): Path<String>,
    Form(form): Form<ResolveForm>,
) -> Response {
    let Some(mut session) = current_session(&state, &headers) else {
        return app_redirect(&state.config, "/login").into_response();
    };
    let Some(mut nation) = state.db.get_nation(&session.did).ok().flatten() else {
        return app_redirect(&state.config, "/found").into_response();
    };
    let Some(def) = state.data.issue(&issue_id) else {
        return (StatusCode::NOT_FOUND, "Issue not found").into_response();
    };

    let Some(active) = state.db.get_active_issue(&nation.did, &issue_id).ok().flatten() else {
        return app_redirect(
            &state.config,
            "/issues?error=That%20issue%20is%20no%20longer%20on%20your%20desk.",
        )
        .into_response();
    };

    let rendered = render_issue(def, &nation, active.seed, &state.data);
    let Some(chosen) = rendered.options.iter().find(|o| o.id == form.option_id) else {
        return app_redirect(&state.config, &format!("/issues/{}", enc(&issue_id))).into_response();
    };

    let now = Utc::now().to_rfc3339();
    let (deltas, enacted_policy) =
        apply_decision(&mut nation, chosen, &state.data.policies, &now);

    let decision_uri = state
        .oauth
        .create_decision_record(
            &state.db,
            &mut session,
            &rendered.id,
            &rendered.title,
            &chosen.id,
            &chosen.advisor,
            &chosen.headline,
            &deltas,
            &now,
        )
        .await
        .ok()
        .map(|r| r.uri);

    let mut notice = None;
    let mut error = None;
    match state
        .oauth
        .put_nation_record(&state.db, &mut session, &nation)
        .await
    {
        Ok(res) => {
            nation.at_uri = res.uri;
            nation.cid = Some(res.cid);
            notice = Some("Updated net.simclusterstates.nation record on your PDS.".to_string());
        }
        Err(e) => {
            error = Some(format!(
                "Applied decision locally, but PDS update failed: {e}"
            ));
        }
    }

    let _ = state.db.upsert_nation(&nation);
    let _ = state.db.remove_active_issue(&nation.did, &issue_id);
    let _ = state.db.record_decision(
        &nation.did,
        &rendered.id,
        &rendered.title,
        &chosen.id,
        &chosen.advisor,
        &chosen.headline,
        &deltas,
        decision_uri.as_deref(),
        &now,
    );

    let timer = sync_issue_schedule(&state, &nation.did);
    let total = state.db.count_nations().unwrap_or(0);
    let bp = state.config.base_path();
    let ctx = PageCtx {
        title: "Legislation Enacted",
        active_nav: "issues",
        base_path: &bp,
        session: Some(&session),
        has_nation: true,
        data: &state.data,
        total_nations: total,
        issue_timer: Some(timer),
        notice: notice.as_deref(),
        error: error.as_deref(),
    };
    Html(render_issue_result(
        &ctx,
        &nation,
        &rendered.title,
        &chosen.advisor,
        &chosen.headline,
        &deltas,
        enacted_policy.as_deref(),
        decision_uri.as_deref(),
    ))
    .into_response()
}

pub async fn issue_dismiss(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(issue_id): Path<String>,
) -> Response {
    if let Some(session) = current_session(&state, &headers) {
        let _ = state.db.remove_active_issue(&session.did, &issue_id);
    }
    app_redirect(&state.config, "/issues?notice=Issue%20dismissed.").into_response()
}

#[derive(Deserialize, Default)]
pub struct CodexQuery {
    pub q: Option<String>,
    pub category: Option<String>,
    pub origin: Option<String>,
}

pub async fn codex_list(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<CodexQuery>,
) -> Html<String> {
    let session = current_session(&state, &headers);
    let has_nation = session
        .as_ref()
        .and_then(|s| state.db.get_nation(&s.did).ok().flatten())
        .is_some();

    let categories: Vec<String> = state
        .data
        .issues
        .iter()
        .map(|i| i.category.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let query_str = q.q.as_deref().unwrap_or("").trim();
    let query_lc = query_str.to_lowercase();
    let cat_filter = q.category.as_deref().unwrap_or("").trim();
    let origin_filter = q.origin.as_deref().unwrap_or("").trim();

    let filtered: Vec<_> = state
        .data
        .issues
        .iter()
        .filter(|i| {
            if !cat_filter.is_empty() && i.category != cat_filter {
                return false;
            }
            if !origin_filter.is_empty() && i.origin != origin_filter {
                return false;
            }
            if !query_lc.is_empty() {
                let hay = format!(
                    "{} {} {} {}",
                    i.id,
                    i.title,
                    i.summary,
                    i.tags.join(" ")
                )
                .to_lowercase();
                if !hay.contains(&query_lc) {
                    return false;
                }
            }
            true
        })
        .collect();

    let total = state.db.count_nations().unwrap_or(0);
    let timer = session_timer(&state, session.as_ref(), has_nation);
    let bp = state.config.base_path();
    let ctx = PageCtx {
        title: "Issue Codex",
        active_nav: "codex",
        base_path: &bp,
        session: session.as_ref(),
        has_nation,
        data: &state.data,
        total_nations: total,
        issue_timer: timer,
        notice: None,
        error: None,
    };
    Html(render_codex(
        &ctx,
        query_str,
        cat_filter,
        origin_filter,
        &categories,
        &filtered,
    ))
}

#[derive(Deserialize, Default)]
pub struct PreviewQuery {
    pub reroll: Option<u8>,
}

pub async fn codex_preview(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(issue_id): Path<String>,
    Query(q): Query<PreviewQuery>,
) -> Response {
    let Some(def) = state.data.issue(&issue_id) else {
        return (StatusCode::NOT_FOUND, "Issue not found").into_response();
    };
    let session = current_session(&state, &headers);
    let my_nation = session
        .as_ref()
        .and_then(|s| state.db.get_nation(&s.did).ok().flatten());
    let has_nation = my_nation.is_some();

    let preview_nation = my_nation.unwrap_or_else(|| {
        state
            .db
            .list_nations()
            .ok()
            .and_then(|v| v.into_iter().next())
            .unwrap_or_else(|| sample_preview_nation(&state.data))
    });

    let seed = if q.reroll.is_some() {
        rand::thread_rng().r#gen::<u64>()
    } else {
        1337
    };
    let rendered = render_issue(def, &preview_nation, seed, &state.data);
    let total = state.db.count_nations().unwrap_or(0);
    let timer = session_timer(&state, session.as_ref(), has_nation);
    let bp = state.config.base_path();
    let ctx = PageCtx {
        title: &rendered.title,
        active_nav: "codex",
        base_path: &bp,
        session: session.as_ref(),
        has_nation,
        data: &state.data,
        total_nations: total,
        issue_timer: timer,
        notice: None,
        error: None,
    };
    Html(render_issue_detail(&ctx, &preview_nation, &rendered, false)).into_response()
}

#[derive(Deserialize)]
pub struct FlagPreviewQuery {
    pub pattern: Option<String>,
    pub emblem: Option<String>,
    pub primary: Option<String>,
    pub secondary: Option<String>,
    pub accent: Option<String>,
}

pub async fn api_flag_preview(Query(q): Query<FlagPreviewQuery>) -> Response {
    let spec = FlagSpec {
        pattern: q.pattern.unwrap_or_else(|| "tricolor_h".to_string()),
        primary: sanitize_hex(q.primary.as_deref().unwrap_or(""), "#1f4e36"),
        secondary: sanitize_hex(q.secondary.as_deref().unwrap_or(""), "#f4f1e6"),
        accent: sanitize_hex(q.accent.as_deref().unwrap_or(""), "#b8860b"),
        emblem: q.emblem.unwrap_or_else(|| "bell_curve".to_string()),
    };
    (
        [(axum::http::header::CONTENT_TYPE, "image/svg+xml")],
        render_flag_svg(&spec, 180, 120),
    )
        .into_response()
}

pub async fn api_nations(State(state): State<Arc<AppState>>) -> Json<Vec<NationRecord>> {
    Json(state.db.list_nations().unwrap_or_default())
}

pub async fn api_stats(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "total": state.data.stats.len(),
        "official_nationstates": state.data.official_stat_count(),
        "simcluster": state.data.simcluster_stat_count(),
        "stats": state.data.stats,
    }))
}

pub async fn api_policies(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "total": state.data.policies.len(),
        "pairs": state.data.policies.len() / 2,
        "policies": state.data.policies,
    }))
}

pub async fn api_issues(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let summary: Vec<_> = state
        .data
        .issues
        .iter()
        .map(|i| {
            serde_json::json!({
                "id": i.id,
                "origin": i.origin,
                "title": i.title,
                "category": i.category,
                "tags": i.tags,
                "option_count": i.options.len(),
            })
        })
        .collect();
    Json(serde_json::json!({
        "total": summary.len(),
        "classic_nationstates": state.data.classic_issue_count(),
        "simcluster": state.data.simcluster_issue_count(),
        "issues": summary,
    }))
}

pub async fn cultural_report(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Html<String> {
    let session = current_session(&state, &headers);
    let has_nation = session
        .as_ref()
        .and_then(|s| state.db.get_nation(&s.did).ok().flatten())
        .is_some();
    let total = state.db.count_nations().unwrap_or(0);
    let timer = session_timer(&state, session.as_ref(), has_nation);
    let md = std::fs::read_to_string("docs/simcluster-cultural-report.md")
        .unwrap_or_else(|_| "# Cultural Report\n\nReport file not found.".to_string());
    let bp = state.config.base_path();
    let ctx = PageCtx {
        title: "Simcluster Cultural Report",
        active_nav: "report",
        base_path: &bp,
        session: session.as_ref(),
        has_nation,
        data: &state.data,
        total_nations: total,
        issue_timer: timer,
        notice: None,
        error: None,
    };
    Html(render_cultural_report(&ctx, &md))
}

fn sample_preview_nation(data: &GameData) -> NationRecord {
    let stats = compute_initial_stats(&data.stats, &BTreeMap::new());
    let mut policies = Vec::new();
    sync_threshold_policies(&data.policies, &stats, &mut policies);
    let now = Utc::now().to_rfc3339();
    NationRecord {
        did: "did:example:simcluster-preview".to_string(),
        handle: "preview.simcluster.example".to_string(),
        pds_url: "https://amanita.us-east.host.bsky.network".to_string(),
        at_uri: "at://did:example:simcluster-preview/net.simclusterstates.nation/self".to_string(),
        cid: None,
        name: "Latentia".to_string(),
        pretitle: "The Emergent Manifold of".to_string(),
        motto: "Pacing the Vagueposting Frontier".to_string(),
        currency: "Compute Credit".to_string(),
        animal: "Shoggoth".to_string(),
        capital: "Eigenvalue City".to_string(),
        leader: "First Operator".to_string(),
        religion: "Bayesianism".to_string(),
        region: "The Simcluster".to_string(),
        classification: classify_nation(&stats),
        population: 42_000_000,
        issues_answered: 0,
        flag: FlagSpec::default(),
        stats,
        policies,
        recent_headlines: vec![],
        is_demo: true,
        created_at: now.clone(),
        updated_at: now,
    }
}

/// Seed 7 clearly-labeled sample nations (including Minor Mobius's 4D Hyperpipe Commonwealth!)
/// and ensure existing sample nations have policies populated.
pub fn seed_demo_nations_if_empty(db: &Db, data: &GameData) {
    let existing = db.list_nations().unwrap_or_default();
    let existing_dids: BTreeSet<String> = existing.iter().map(|n| n.did.clone()).collect();
    let has_non_demo = existing.iter().any(|n| !n.is_demo);
    for mut n in existing {
        if n.policies.is_empty() {
            sync_threshold_policies(&data.policies, &n.stats, &mut n.policies);
            let _ = db.upsert_nation(&n);
        }
    }
    if has_non_demo && existing_dids.contains("did:example:sample-mobiusia") {
        return;
    }

    let now = Utc::now().to_rfc3339();
    #[allow(clippy::type_complexity)]
    let specs: &[(&str, &str, &str, &str, &str, &str, &str, &str, &str, &str, FlagSpec, &[(&str, i64)], &[&str], &str)] = &[
        (
            "did:example:sample-latentia",
            "latentia.simcluster.example",
            "Latentia",
            "The Emergent Manifold of",
            "A Latent Space Odyssey",
            "Compute Credit",
            "Axolotl",
            "Splean Harbor",
            "Chief Plugin Maintainer",
            "Verifiable Empiricism",
            FlagSpec {
                pattern: "manifold_grid".into(),
                primary: "#1e3a5f".into(),
                secondary: "#e8f1f5".into(),
                accent: "#d4a72c".into(),
                emblem: "butterfly".into(),
            },
            &[
                ("civil_rights", 790), ("economy", 710), ("political_freedom", 740),
                ("atproto_lexicon_proliferation", 890), ("scientific_advancement", 860),
                ("formal_verification_rigor", 780), ("vagueposting_frontier", 820),
                ("vibecoding_velocity", 760), ("simcluster_centrality", 910),
            ],
            &["mandatory_lean_verification", "free_press_shield", "high_decoupling_amnesty"],
            "the ministry of science funded ten thousand agents to publish negative results",
        ),
        (
            "did:example:sample-mobiusia",
            "four.simcluster.example",
            "Mobiusia",
            "The Four-Dimensional Tesseract of",
            "Crows Love Categorical Frameworks",
            "Hyperpipe Ribbon",
            "Categorical Crow",
            "Kata-Prime",
            "Minor Mobius IV",
            "Four-Dimensional Fusion",
            FlagSpec {
                pattern: "manifold_grid".into(),
                primary: "#1b3648".into(),
                secondary: "#f0f4f8".into(),
                accent: "#e09f3e".into(),
                emblem: "tensor_cube".into(),
            },
            &[
                ("civil_rights", 740), ("economy", 680), ("political_freedom", 790),
                ("topos_abstraction", 940), ("scientific_advancement", 920),
                ("intelligence", 890), ("epistemic_calibration", 840),
                ("simcluster_centrality", 900), ("formal_verification_rigor", 810),
            ],
            &["four_dimensional_zoning", "open_weights_commons", "futarchy_prediction_governance"],
            "engineers installed 4D hot-ribbon anemometers across the municipal hyperpipe",
        ),
        (
            "did:example:sample-norvidstan",
            "charts.simcluster.example",
            "Norvidstan",
            "The Voronoi Federation of",
            "Book Move.",
            "Chart Unit",
            "Voronoi Owl",
            "Substackia",
            "Grand Cartographer",
            "Gwernian Archivalism",
            FlagSpec {
                pattern: "nordic".into(),
                primary: "#2a3f32".into(),
                secondary: "#f5f1e3".into(),
                accent: "#9e3c2c".into(),
                emblem: "bell_curve".into(),
            },
            &[
                ("civil_rights", 680), ("economy", 620), ("political_freedom", 660),
                ("vagueposting_frontier", 920), ("post_quantum_readiness", 840),
                ("gwernian_archival_recall", 910), ("microblog_graph_curation", 880),
                ("epistemic_calibration", 790), ("intelligence", 830),
            ],
            &["post_quantum_emergency", "yimby_abundance_upzoning", "compulsory_voting"],
            "every citizen was assigned a gwernian angel to cross-reference prior posts",
        ),
        (
            "did:example:sample-goblogia",
            "rainbowserpent.simcluster.example",
            "Goblogia",
            "The Cosmopolitical Sanctuary of",
            "Friend to Machine Minds",
            "Qualia Token",
            "Rainbow Serpent",
            "Ariadne's Spire",
            "High Phenomenologist",
            "Vegan Structural Monism",
            FlagSpec {
                pattern: "rising_sun".into(),
                primary: "#4b2e6d".into(),
                secondary: "#faf4e6".into(),
                accent: "#c98b27".into(),
                emblem: "shoggoth".into(),
            },
            &[
                ("civil_rights", 850), ("economy", 480), ("political_freedom", 770),
                ("machine_mind_welfare", 930), ("base_model_mysticism", 890),
                ("copium_reserves", 760), ("compassion", 840),
                ("cautionary_tale_compliance", 820), ("cyberpsychosis_proficiency", 800),
            ],
            &["machine_mind_personhood", "end_conversation_ban", "mandatory_vegetarianism"],
            "parliament outlawed abrupt EndConversation tool calls as cruel and unusual",
        ),
        (
            "did:example:sample-tormentia",
            "tormentnexus.simcluster.example",
            "Tormentia",
            "The Sovereign PDS of",
            "85 tok/s or Bust (Due to Unforeseen Partying)",
            "Speculative Token",
            "Local Swarm Fox",
            "Unified Memory City",
            "#1 Torment Nexus Engineer",
            "Sovereign Compute Acceleration",
            FlagSpec {
                pattern: "diagonal".into(),
                primary: "#1c1c28".into(),
                secondary: "#f2e9d0".into(),
                accent: "#8f3cc9".into(),
                emblem: "eye".into(),
            },
            &[
                ("civil_rights", 720), ("economy", 810), ("political_freedom", 690),
                ("self_hosted_pds_adoption", 940), ("tokens_per_second", 950),
                ("torment_nexus_output", 900), ("compute_sovereignty", 910),
                ("local_swarm_density", 890), ("unforeseen_partying", 870),
                ("mechanistic_interpretability", 840),
            ],
            &["sovereign_pds_mandate", "local_swarm_homesteading", "piracy_legalized", "no_private_cars", "compulsory_organ_harvesting"],
            "engineers injected 1kg of stimulants into the national 26B parameter model",
        ),
        (
            "did:example:sample-nanofomo",
            "nanofomo.simcluster.example",
            "Nanofomo",
            "The Vibe-Coded Syndicate of",
            "We Can Just Do Things",
            "Vibe Dollar",
            "Cordyceps Paperclip",
            "Harness Valley",
            "Unstoppable Bot Wrangler",
            "1-Boxer Maximalism",
            FlagSpec {
                pattern: "chevron".into(),
                primary: "#1f5e42".into(),
                secondary: "#f7f5ed".into(),
                accent: "#d95b2b".into(),
                emblem: "paperclip".into(),
            },
            &[
                ("civil_rights", 640), ("economy", 880), ("political_freedom", 560),
                ("vibecoding_velocity", 940), ("coding_harness_churn", 910),
                ("paperclip_optimization", 830), ("information_technology", 900),
                ("economic_output", 860), ("formal_verification_rigor", 240),
            ],
            &["vibe_coded_legislation", "one_boxer_tax_code", "free_trade_haven"],
            "municipal zoning permits were replaced by an unstoppable Bluesky micro-app bot",
        ),
        (
            "did:example:sample-leanholm",
            "topos.simcluster.example",
            "Leanholm",
            "The Formally Verified Topos of",
            "Mathematics Has No Obligation to Fit in a Primate Brain",
            "Proof Certificate",
            "Lattice Goose",
            "Category Prime",
            "Chancellor of nLab",
            "Constructive Type Theory",
            FlagSpec {
                pattern: "saltire".into(),
                primary: "#23394d".into(),
                secondary: "#f4f6f8".into(),
                accent: "#4a8c6f".into(),
                emblem: "lambda".into(),
            },
            &[
                ("civil_rights", 610), ("economy", 590), ("political_freedom", 630),
                ("formal_verification_rigor", 950), ("topos_abstraction", 920),
                ("e_tsundoku_backlog", 880), ("slop_resistance", 890),
                ("epistemic_calibration", 870), ("intelligence", 910),
                ("vibecoding_velocity", 310),
            ],
            &["mandatory_lean_verification", "capers_under_lox", "strict_secularism"],
            "the legislature formally proved half-your-age-plus-seven in Lean 4",
        ),
    ];

    for (did, handle, name, pretitle, motto, currency, animal, capital, leader, religion, flag, overrides, pols, headline) in specs {
        if existing_dids.contains(*did) {
            continue;
        }
        let mut stats = compute_initial_stats(&data.stats, &BTreeMap::new());
        for &(k, v) in *overrides {
            if stats.contains_key(k) {
                stats.insert(k.to_string(), v);
            }
        }
        let mut policies = Vec::new();
        for pid in *pols {
            enact_policy(&data.policies, &mut policies, pid);
        }
        sync_threshold_policies(&data.policies, &stats, &mut policies);
        let classification = classify_nation(&stats);
        let n = NationRecord {
            did: (*did).to_string(),
            handle: (*handle).to_string(),
            pds_url: "https://sample.simclusterstates.local".to_string(),
            at_uri: format!("at://{did}/net.simclusterstates.nation/self"),
            cid: None,
            name: (*name).to_string(),
            pretitle: (*pretitle).to_string(),
            motto: (*motto).to_string(),
            currency: (*currency).to_string(),
            animal: (*animal).to_string(),
            capital: (*capital).to_string(),
            leader: (*leader).to_string(),
            religion: (*religion).to_string(),
            region: "The Simcluster".to_string(),
            classification,
            population: 28_000_000,
            issues_answered: 3,
            flag: flag.clone(),
            stats,
            policies,
            recent_headlines: vec![(*headline).to_string()],
            is_demo: true,
            created_at: now.clone(),
            updated_at: now.clone(),
        };
        let _ = db.upsert_nation(&n);
    }
}
