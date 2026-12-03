use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use axum::extract::{Form, Path, Query, State};
use axum::http::header::{COOKIE, SET_COOKIE};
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
use crate::game::flags::{FlagSpec, render_flag_svg, sanitize_hex};
use crate::game::issues::{apply_decision, render_issue};
use crate::game::stats::compute_initial_stats;
use crate::oauth::AtprotoOAuthClient;
use crate::views::{
    PageCtx, render_browse, render_census, render_codex, render_cultural_report, render_found_form,
    render_home, render_issue_detail, render_issue_result, render_issues_inbox, render_login,
    render_nation_profile,
};

fn enc(s: impl AsRef<str>) -> String {
    urlencoding::encode(s.as_ref()).into_owned()
}

pub const SESSION_COOKIE: &str = "scs_session";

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

fn compute_ranks(nations: &[NationRecord], data: &GameData, target_did: &str) -> HashMap<String, usize> {
    let mut ranks = HashMap::new();
    for s in &data.stats {
        let target_val = nations
            .iter()
            .find(|n| n.did == target_did)
            .map(|n| n.stat(&s.id))
            .unwrap_or(500);
        let higher = nations
            .iter()
            .filter(|n| n.stat(&s.id) > target_val)
            .count();
        ranks.insert(s.id.clone(), higher + 1);
    }
    ranks
}

fn ensure_active_issues(state: &AppState, did: &str, target_count: usize) {
    let existing = state.db.list_active_issues(did).unwrap_or_default();
    if existing.len() >= target_count || state.data.issues.is_empty() {
        return;
    }
    let answered: BTreeSet<String> = state
        .db
        .list_answered_issue_ids(did)
        .unwrap_or_default()
        .into_iter()
        .collect();
    let active_ids: BTreeSet<String> = existing.iter().map(|r| r.issue_id.clone()).collect();

    let mut pool: Vec<&str> = state
        .data
        .issues
        .iter()
        .map(|i| i.id.as_str())
        .filter(|id| !active_ids.contains(*id) && !answered.contains(*id))
        .collect();
    if pool.is_empty() {
        pool = state
            .data
            .issues
            .iter()
            .map(|i| i.id.as_str())
            .filter(|id| !active_ids.contains(*id))
            .collect();
    }

    let mut rng = rand::thread_rng();
    let needed = target_count.saturating_sub(existing.len());
    for _ in 0..needed {
        if pool.is_empty() {
            break;
        }
        let idx = rng.gen_range(0..pool.len());
        let chosen = pool.swap_remove(idx);
        let _ = state.db.add_active_issue(&ActiveIssueRow {
            did: did.to_string(),
            issue_id: chosen.to_string(),
            seed: rng.r#gen::<u64>(),
            created_at: Utc::now().to_rfc3339(),
        });
    }
}

#[derive(Deserialize, Default)]
pub struct FlashQuery {
    pub notice: Option<String>,
    pub error: Option<String>,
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
    let ctx = PageCtx {
        title: "Home",
        active_nav: "home",
        session: session.as_ref(),
        has_nation: my_nation.is_some(),
        data: &state.data,
        total_nations: nations.len(),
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
    let ctx = PageCtx {
        title: "PDS OAuth Login",
        active_nav: "login",
        session: session.as_ref(),
        has_nation,
        data: &state.data,
        total_nations: total,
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
            Redirect::to(&format!("/login?error={msg}")).into_response()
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
        return Redirect::to(&format!("/login?error={msg}")).into_response();
    }

    let (Some(st), Some(code), Some(iss)) = (q.state, q.code, q.iss) else {
        let msg = urlencoding::encode("Missing OAuth callback parameters (state/code/iss).");
        return Redirect::to(&format!("/login?error={msg}")).into_response();
    };

    match state
        .oauth
        .complete_callback(&state.db, &st, &code, &iss)
        .await
    {
        Ok(session) => {
            // Try pulling an existing nation record from the user's PDS automatically!
            let mut has_nation = state
                .db
                .get_nation(&session.did)
                .ok()
                .flatten()
                .is_some();
            if !has_nation {
                if let Ok(Some(remote_nation)) = state.oauth.fetch_public_nation(&session.did).await {
                    let _ = state.db.upsert_nation(&remote_nation);
                    has_nation = true;
                }
            }

            let target = if has_nation {
                format!(
                    "/my-nation?notice={}",
                    urlencoding::encode(&format!("Signed in via PDS OAuth as @{}", session.handle))
                )
            } else {
                format!(
                    "/found?notice={}",
                    urlencoding::encode(&format!(
                        "Signed in as @{}! Found your nation to publish a record to your PDS.",
                        session.handle
                    ))
                )
            };

            let cookie = format!(
                "{SESSION_COOKIE}={}; Path=/; HttpOnly; SameSite=Lax; Max-Age=86400",
                session.session_id
            );
            let mut headers = HeaderMap::new();
            headers.insert(SET_COOKIE, cookie.parse().unwrap());
            (headers, Redirect::to(&target)).into_response()
        }
        Err(e) => {
            let msg = enc(format!("OAuth callback failed: {e}"));
            Redirect::to(&format!("/login?error={msg}")).into_response()
        }
    }
}

pub async fn logout(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Some(sid) = extract_cookie(&headers, SESSION_COOKIE) {
        let _ = state.db.delete_session(&sid);
    }
    let cookie = format!("{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0");
    let mut out_headers = HeaderMap::new();
    out_headers.insert(SET_COOKIE, cookie.parse().unwrap());
    (
        out_headers,
        Redirect::to("/?notice=Signed%20out%20successfully."),
    )
        .into_response()
}

pub async fn oauth_client_metadata(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    Json(state.config.client_metadata_json())
}

pub async fn found_page(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(flash): Query<FlashQuery>,
) -> Response {
    let Some(session) = current_session(&state, &headers) else {
        return Redirect::to("/login?error=Sign%20in%20with%20your%20PDS%20to%20found%20a%20nation.")
            .into_response();
    };
    let existing = state.db.get_nation(&session.did).ok().flatten();
    let total = state.db.count_nations().unwrap_or(0);
    let ctx = PageCtx {
        title: "Found Your Nation",
        active_nav: "found",
        session: Some(&session),
        has_nation: existing.is_some(),
        data: &state.data,
        total_nations: total,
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
        return Redirect::to("/login?error=Please%20sign%20in%20first.").into_response();
    };

    let name = fields
        .get("name")
        .map(|s| s.trim())
        .unwrap_or("")
        .to_string();
    if name.is_empty() || name.len() > 64 {
        return Redirect::to("/found?error=Nation%20name%20must%20be%201%E2%80%9364%20characters.")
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
        primary: sanitize_hex(fields.get("flag_primary").map(|s| s.as_str()).unwrap_or(""), "#1f4e36"),
        secondary: sanitize_hex(fields.get("flag_secondary").map(|s| s.as_str()).unwrap_or(""), "#f4f1e6"),
        accent: sanitize_hex(fields.get("flag_accent").map(|s| s.as_str()).unwrap_or(""), "#b8860b"),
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
        recent_headlines: existing
            .as_ref()
            .map(|e| e.recent_headlines.clone())
            .unwrap_or_else(|| vec!["the nation was formally chartered on its sovereign ATProto PDS".to_string()]),
        is_demo: false,
        created_at: existing
            .as_ref()
            .map(|e| e.created_at.clone())
            .unwrap_or_else(|| now.clone()),
        updated_at: now,
    };

    // Write canonical `net.simclusterstates.nation` record to the user's PDS!
    let write_res = state
        .oauth
        .put_nation_record(&state.db, &mut session, &nation)
        .await;
    match write_res {
        Ok(rec) => {
            nation.at_uri = rec.uri;
            nation.cid = Some(rec.cid);
            if let Err(e) = state.db.upsert_nation(&nation) {
                let msg = enc(format!("Record written to PDS, but local index failed: {e}"));
                return Redirect::to(&format!("/found?error={msg}")).into_response();
            }

            // Optional Bluesky announcement post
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
                match state.oauth.create_bsky_post(&state.db, &mut session, &post_text).await {
                    Ok(_) => notice.push_str(" Also announced on Bluesky."),
                    Err(e) => notice.push_str(&format!(" (Bluesky post skipped: {e})")),
                }
            }

            ensure_active_issues(&state, &nation.did, 5);
            Redirect::to(&format!("/my-nation?notice={}", urlencoding::encode(&notice)))
                .into_response()
        }
        Err(e) => {
            let msg = enc(format!("Failed to write record to PDS: {e}"));
            Redirect::to(&format!("/found?error={msg}")).into_response()
        }
    }
}

pub async fn my_nation(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(flash): Query<FlashQuery>,
) -> Response {
    let Some(session) = current_session(&state, &headers) else {
        return Redirect::to("/login").into_response();
    };
    let Some(nation) = state.db.get_nation(&session.did).ok().flatten() else {
        return Redirect::to("/found").into_response();
    };
    let all_nations = state.db.list_nations().unwrap_or_default();
    let ranks = compute_ranks(&all_nations, &state.data, &nation.did);
    let decisions = state.db.list_decisions(&nation.did, 15).unwrap_or_default();
    let ctx = PageCtx {
        title: &nation.full_title(),
        active_nav: "my_nation",
        session: Some(&session),
        has_nation: true,
        data: &state.data,
        total_nations: all_nations.len(),
        notice: flash.notice.as_deref(),
        error: flash.error.as_deref(),
    };
    Html(render_nation_profile(
        &ctx,
        &nation,
        &ranks,
        all_nations.len(),
        &decisions,
        true,
    ))
    .into_response()
}

pub async fn my_nation_resync(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Response {
    let Some(mut session) = current_session(&state, &headers) else {
        return Redirect::to("/login").into_response();
    };
    let Some(mut nation) = state.db.get_nation(&session.did).ok().flatten() else {
        return Redirect::to("/found").into_response();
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
            Redirect::to("/my-nation?notice=Re-published%20nation%20record%20to%20your%20PDS.")
                .into_response()
        }
        Err(e) => Redirect::to(&format!(
            "/my-nation?error={}",
            urlencoding::encode(&format!("PDS sync failed: {e}"))
        ))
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
    let is_owner = session.as_ref().map(|s| s.did == nation.did).unwrap_or(false);
    let title = nation.full_title();
    let ctx = PageCtx {
        title: &title,
        active_nav: if is_owner { "my_nation" } else { "browse" },
        session: session.as_ref(),
        has_nation,
        data: &state.data,
        total_nations: all_nations.len(),
        notice: flash.notice.as_deref(),
        error: flash.error.as_deref(),
    };
    Html(render_nation_profile(
        &ctx,
        &nation,
        &ranks,
        all_nations.len(),
        &decisions,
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

    let ctx = PageCtx {
        title: "Browse Nations",
        active_nav: "browse",
        session: session.as_ref(),
        has_nation,
        data: &state.data,
        total_nations: all.len(),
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
        Ok(Some(nation)) => {
            let _ = state.db.upsert_nation(&nation);
            let msg = enc(format!(
                "Synced {} (@{}) directly from {}",
                nation.full_title(),
                nation.handle,
                nation.pds_url
            ));
            Redirect::to(&format!(
                "/nation/{}?notice={msg}",
                enc(&nation.did)
            ))
            .into_response()
        }
        Ok(None) => {
            let msg = enc(format!(
                "No net.simclusterstates.nation record found on PDS for '{}'.",
                form.actor.trim()
            ));
            Redirect::to(&format!("/browse?error={msg}")).into_response()
        }
        Err(e) => {
            let msg = enc(format!("PDS lookup failed: {e}"));
            Redirect::to(&format!("/browse?error={msg}")).into_response()
        }
    }
}

pub async fn census_default(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Response {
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

    let title = format!("World Census: {}", stat_def.name);
    let ctx = PageCtx {
        title: &title,
        active_nav: "census",
        session: session.as_ref(),
        has_nation,
        data: &state.data,
        total_nations: nations.len(),
        notice: None,
        error: None,
    };
    Html(render_census(&ctx, stat_def, &nations)).into_response()
}

pub async fn issues_inbox(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(flash): Query<FlashQuery>,
) -> Response {
    let Some(session) = current_session(&state, &headers) else {
        return Redirect::to("/login?error=Sign%20in%20to%20answer%20issues.").into_response();
    };
    let Some(nation) = state.db.get_nation(&session.did).ok().flatten() else {
        return Redirect::to("/found").into_response();
    };

    ensure_active_issues(&state, &nation.did, 5);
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
    let ctx = PageCtx {
        title: "Issues Desk",
        active_nav: "issues",
        session: Some(&session),
        has_nation: true,
        data: &state.data,
        total_nations: total,
        notice: flash.notice.as_deref(),
        error: flash.error.as_deref(),
    };
    Html(render_issues_inbox(&ctx, &nation, &rendered)).into_response()
}

pub async fn issues_draw(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let Some(session) = current_session(&state, &headers) else {
        return Redirect::to("/login").into_response();
    };
    let existing = state.db.list_active_issues(&session.did).unwrap_or_default();
    ensure_active_issues(&state, &session.did, existing.len() + 1);
    Redirect::to("/issues").into_response()
}

pub async fn issue_detail(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(issue_id): Path<String>,
) -> Response {
    let Some(session) = current_session(&state, &headers) else {
        return Redirect::to(&format!("/codex/{}", urlencoding::encode(&issue_id))).into_response();
    };
    let Some(nation) = state.db.get_nation(&session.did).ok().flatten() else {
        return Redirect::to("/found").into_response();
    };
    let Some(def) = state.data.issue(&issue_id) else {
        return (StatusCode::NOT_FOUND, "Issue not found").into_response();
    };

    let seed = if let Ok(Some(active)) = state.db.get_active_issue(&nation.did, &issue_id) {
        active.seed
    } else {
        let s = rand::thread_rng().r#gen::<u64>();
        let _ = state.db.add_active_issue(&ActiveIssueRow {
            did: nation.did.clone(),
            issue_id: issue_id.clone(),
            seed: s,
            created_at: Utc::now().to_rfc3339(),
        });
        s
    };

    let rendered = render_issue(def, &nation, seed, &state.data);
    let total = state.db.count_nations().unwrap_or(0);
    let ctx = PageCtx {
        title: &rendered.title,
        active_nav: "issues",
        session: Some(&session),
        has_nation: true,
        data: &state.data,
        total_nations: total,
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
        return Redirect::to("/login").into_response();
    };
    let Some(mut nation) = state.db.get_nation(&session.did).ok().flatten() else {
        return Redirect::to("/found").into_response();
    };
    let Some(def) = state.data.issue(&issue_id) else {
        return (StatusCode::NOT_FOUND, "Issue not found").into_response();
    };

    let seed = state
        .db
        .get_active_issue(&nation.did, &issue_id)
        .ok()
        .flatten()
        .map(|a| a.seed)
        .unwrap_or(42);
    let rendered = render_issue(def, &nation, seed, &state.data);
    let Some(chosen) = rendered.options.iter().find(|o| o.id == form.option_id) else {
        return Redirect::to(&format!("/issues/{}", urlencoding::encode(&issue_id))).into_response();
    };

    let now = Utc::now().to_rfc3339();
    let deltas = apply_decision(&mut nation, chosen, &now);

    // Publish decision + updated nation state to the user's PDS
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
    ensure_active_issues(&state, &nation.did, 5);

    let total = state.db.count_nations().unwrap_or(0);
    let ctx = PageCtx {
        title: "Legislation Enacted",
        active_nav: "issues",
        session: Some(&session),
        has_nation: true,
        data: &state.data,
        total_nations: total,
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
        ensure_active_issues(&state, &session.did, 5);
    }
    Redirect::to("/issues?notice=Issue%20dismissed.").into_response()
}

#[derive(Deserialize, Default)]
pub struct CodexQuery {
    pub q: Option<String>,
    pub category: Option<String>,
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

    let filtered: Vec<_> = state
        .data
        .issues
        .iter()
        .filter(|i| {
            if !cat_filter.is_empty() && i.category != cat_filter {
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
    let ctx = PageCtx {
        title: "Issue Codex",
        active_nav: "codex",
        session: session.as_ref(),
        has_nation,
        data: &state.data,
        total_nations: total,
        notice: None,
        error: None,
    };
    Html(render_codex(&ctx, query_str, cat_filter, &categories, &filtered))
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
    let ctx = PageCtx {
        title: &rendered.title,
        active_nav: "codex",
        session: session.as_ref(),
        has_nation,
        data: &state.data,
        total_nations: total,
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

pub async fn api_issues(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let summary: Vec<_> = state
        .data
        .issues
        .iter()
        .map(|i| {
            serde_json::json!({
                "id": i.id,
                "title": i.title,
                "category": i.category,
                "tags": i.tags,
                "option_count": i.options.len(),
            })
        })
        .collect();
    Json(serde_json::json!({
        "total": summary.len(),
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
    let md = std::fs::read_to_string("docs/simcluster-cultural-report.md")
        .unwrap_or_else(|_| "# Cultural Report\n\nReport file not found.".to_string());
    let ctx = PageCtx {
        title: "Simcluster Cultural Report",
        active_nav: "report",
        session: session.as_ref(),
        has_nation,
        data: &state.data,
        total_nations: total,
        notice: None,
        error: None,
    };
    Html(render_cultural_report(&ctx, &md))
}

fn sample_preview_nation(data: &GameData) -> NationRecord {
    let stats = compute_initial_stats(&data.stats, &BTreeMap::new());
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
        recent_headlines: vec![],
        is_demo: true,
        created_at: now.clone(),
        updated_at: now,
    }
}

/// Seed 6 clearly-labeled sample nations when the database is empty so browsing and World Census
/// rankings are immediately fun to explore before live PDS accounts join.
pub fn seed_demo_nations_if_empty(db: &Db, data: &GameData) {
    if db.count_nations().unwrap_or(0) > 0 {
        return;
    }
    let now = Utc::now().to_rfc3339();
    let specs: &[(&str, &str, &str, &str, &str, &str, &str, &str, &str, &str, FlagSpec, &[(&str, i64)], &str)] = &[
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
            "the ministry of science funded ten thousand agents to publish negative results",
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
            "Machine-Mind Cosmopolitics",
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
            "the legislature formally proved half-your-age-plus-seven in Lean 4",
        ),
    ];

    for (did, handle, name, pretitle, motto, currency, animal, capital, leader, religion, flag, overrides, headline) in specs {
        let mut stats = compute_initial_stats(&data.stats, &BTreeMap::new());
        for &(k, v) in *overrides {
            if stats.contains_key(k) {
                stats.insert(k.to_string(), v);
            }
        }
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
            recent_headlines: vec![(*headline).to_string()],
            is_demo: true,
            created_at: now.clone(),
            updated_at: now.clone(),
        };
        let _ = db.upsert_nation(&n);
    }
}
