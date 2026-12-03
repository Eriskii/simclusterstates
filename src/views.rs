use std::collections::{BTreeMap, HashMap};

use crate::config::Config;
use crate::db::{DecisionRow, NationRecord, Session};
use crate::game::GameData;
use crate::game::classification::generate_nation_prose;
use crate::game::dimensions::{
    ManifoldPoint, MobiusReport, render_radar_svg, render_world_manifold_svg,
};
use crate::game::flags::{FLAG_EMBLEMS, FLAG_PATTERNS, render_flag_svg};
use crate::game::icons::{policy_icon, stat_icon};
use crate::game::issues::RenderedIssue;
use crate::game::policies::PolicyDef;
use crate::game::stats::{
    STARTER_QUIZ, StatDef, category_order, category_title, civil_rights_tier, economy_tier,
    format_population, format_score, political_freedom_tier,
};

pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct IssueTimerStatus {
    pub active_count: usize,
    pub max_queued: usize,
    /// Seconds until next issue arrives, or None if queue is full.
    pub secs_until_next: Option<i64>,
    pub interval_secs: i64,
}

impl IssueTimerStatus {
    pub fn format_countdown(&self) -> String {
        match self.secs_until_next {
            None => format!("Desk full ({}/{})", self.active_count, self.max_queued),
            Some(s) if s <= 0 => "Arriving now!".to_string(),
            Some(s) => {
                let h = s / 3600;
                let m = (s % 3600) / 60;
                let sec = s % 60;
                if h > 0 {
                    format!("{h}h {m:02}m {sec:02}s")
                } else {
                    format!("{m}m {sec:02}s")
                }
            }
        }
    }
}

pub struct PageCtx<'a> {
    pub title: &'a str,
    pub active_nav: &'a str,
    pub base_path: &'a str,
    pub session: Option<&'a Session>,
    pub has_nation: bool,
    pub data: &'a GameData,
    pub total_nations: usize,
    pub issue_timer: Option<IssueTimerStatus>,
    pub notice: Option<&'a str>,
    pub error: Option<&'a str>,
}

fn prefix_root_attr(html: &str, needle: &str, base_path: &str) -> String {
    let mut out = String::with_capacity(html.len() + 256);
    let mut rest = html;
    while let Some(idx) = rest.find(needle) {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + needle.len()..];
        if after.starts_with('/') {
            // Preserve protocol-relative URLs like `href="//..."`
            out.push_str(needle);
        } else {
            out.push_str(&needle[..needle.len() - 1]);
            out.push_str(base_path);
            out.push('/');
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

pub fn apply_base_path(html: String, base_path: &str) -> String {
    let bp = base_path.trim_end_matches('/');
    if bp.is_empty() {
        return html;
    }
    let s = prefix_root_attr(&html, "href=\"/", bp);
    let s = prefix_root_attr(&s, "action=\"/", bp);
    let s = prefix_root_attr(&s, "src=\"/", bp);
    let s = prefix_root_attr(&s, "fetch('/", bp);
    prefix_root_attr(&s, "window.location='/", bp)
}

pub fn layout(ctx: &PageCtx<'_>, body: &str) -> String {
    let topbar_right = if let Some(s) = ctx.session {
        format!(
            r#"<span class="ns-user-pill">@{}</span>
               <form method="post" action="/logout" style="margin:0;display:inline;">
                 <button type="submit" class="ns-btn small secondary">Sign out</button>
               </form>"#,
            esc(&s.handle)
        )
    } else {
        r#"<a href="/login" class="ns-btn small secondary">Sign in with PDS</a>"#.to_string()
    };

    let nav_cls = |key: &str| if ctx.active_nav == key { "active" } else { "" };

    let issue_badge = ctx
        .issue_timer
        .as_ref()
        .map(|t| format!(r#"<span class="ns-pill-count">{}</span>"#, t.active_count))
        .unwrap_or_default();

    let timer_box = ctx
        .issue_timer
        .as_ref()
        .map(|t| {
            let secs_attr = t.secs_until_next.unwrap_or(-1);
            format!(
                r#"<div class="ns-sidebar-timer" data-countdown="{secs_attr}">
                     Next issue: <strong class="js-cd">{cd}</strong>
                   </div>"#,
                cd = esc(&t.format_countdown())
            )
        })
        .unwrap_or_default();

    let nation_links = if ctx.session.is_some() {
        if ctx.has_nation {
            format!(
                r#"<li><a href="/my-nation" class="{}"><span>My Nation</span></a></li>
                   <li><a href="/issues" class="{}"><span>Issues Desk</span>{issue_badge}</a></li>
                   <li><a href="/found" class="{}"><span>Edit / Re-Found</span></a></li>"#,
                nav_cls("my_nation"),
                nav_cls("issues"),
                nav_cls("found"),
            )
        } else {
            format!(
                r#"<li><a href="/found" class="{}"><span>Found Your Nation</span></a></li>"#,
                nav_cls("found")
            )
        }
    } else {
        format!(
            r#"<li><a href="/login" class="{}"><span>PDS OAuth Login</span></a></li>"#,
            nav_cls("login")
        )
    };

    let alert_html = if let Some(err) = ctx.error {
        format!(r#"<div class="ns-alert error">{}</div>"#, esc(err))
    } else if let Some(msg) = ctx.notice {
        format!(r#"<div class="ns-alert">{}</div>"#, esc(msg))
    } else {
        String::new()
    };

    let html = format!(
        r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8"/>
  <meta name="viewport" content="width=device-width, initial-scale=1"/>
  <title>{title} — sim(cluster)states</title>
  <link rel="stylesheet" href="/static/style.css"/>
</head>
<body>
  <header class="ns-topbar">
    <div class="ns-brand">
      <a href="/">sim(cluster)states</a>
      <span class="ns-brand-sub">ATProto Political Simulation // Rust</span>
    </div>
    <div class="ns-topbar-right">{topbar_right}</div>
  </header>

  <div class="ns-shell">
    <aside class="ns-sidebar">
      <div class="ns-nav-section">
        <h4>Nation</h4>
        <ul class="ns-nav-list">
          <li><a href="/" class="{nav_home}"><span>Overview</span></a></li>
          {nation_links}
        </ul>
        {timer_box}
      </div>
      <div class="ns-nav-section">
        <h4>The World</h4>
        <ul class="ns-nav-list">
          <li><a href="/browse" class="{nav_browse}"><span>Browse Nations</span></a></li>
          <li><a href="/census" class="{nav_census}"><span>World Census</span></a></li>
          <li><a href="/policies" class="{nav_policies}"><span>Policies ({policy_count})</span></a></li>
          <li><a href="/dimensions" class="{nav_dimensions}"><span>4D Mobius Lab</span></a></li>
          <li><a href="/codex" class="{nav_codex}"><span>Issue Codex ({issue_count})</span></a></li>
          <li><a href="/report" class="{nav_report}"><span>Cultural Report</span></a></li>
        </ul>
      </div>
      <div class="ns-nav-section">
        <h4>ATProto</h4>
        <ul class="ns-nav-list">
          <li><a href="/oauth/client-metadata.json" target="_blank"><span>OAuth Metadata</span></a></li>
          <li><a href="/oauth/jwks.json" target="_blank"><span>OAuth JWKS</span></a></li>
          <li><a href="/api/nations" target="_blank"><span>Nations JSON</span></a></li>
          <li><a href="/api/stats" target="_blank"><span>Stats Schema ({stat_count})</span></a></li>
        </ul>
      </div>
      <div class="ns-sidebar-meta">
        <strong>{total_nations}</strong> indexed nations<br/>
        <strong>{official_stats}</strong> NS + <strong>{sim_stats}</strong> Sim stats<br/>
        <strong>{policy_count}</strong> bidirectional policies<br/>
        <strong>{classic_issues}</strong> NS + <strong>{sim_issues}</strong> Sim issues<br/>
        Cadence: <strong>1 issue / 2h</strong><br/>
        <code>net.simclusterstates.nation</code>
      </div>
    </aside>

    <main class="ns-main">
      {alert_html}
      {body}
      <footer class="ns-footer">
        sim(cluster)states — sovereign nations stored as ATProto records on your Personal Data Server. Dimensionality diagnostics courtesy of Minor Mobius's ℝ⁸⁶→ℝ⁴ framework.
      </footer>
    </main>
  </div>
  <script>
    (function() {{
      var els = document.querySelectorAll('[data-countdown]');
      if (!els.length) return;
      function fmt(s) {{
        if (s <= 0) return 'Ready — refresh!';
        var h = Math.floor(s / 3600);
        var m = Math.floor((s % 3600) / 60);
        var sec = s % 60;
        var mm = (m < 10 ? '0' : '') + m;
        var ss = (sec < 10 ? '0' : '') + sec;
        return h > 0 ? (h + 'h ' + mm + 'm ' + ss + 's') : (m + 'm ' + ss + 's');
      }}
      setInterval(function() {{
        els.forEach(function(el) {{
          var v = parseInt(el.getAttribute('data-countdown'), 10);
          if (isNaN(v) || v < 0) return;
          v = Math.max(0, v - 1);
          el.setAttribute('data-countdown', String(v));
          var span = el.querySelector('.js-cd');
          if (span) span.textContent = fmt(v);
        }});
      }}, 1000);
    }})();
  </script>
</body>
</html>"#,
        title = esc(ctx.title),
        topbar_right = topbar_right,
        nav_home = nav_cls("home"),
        nation_links = nation_links,
        timer_box = timer_box,
        nav_browse = nav_cls("browse"),
        nav_census = nav_cls("census"),
        nav_policies = nav_cls("policies"),
        nav_dimensions = nav_cls("dimensions"),
        nav_codex = nav_cls("codex"),
        nav_report = nav_cls("report"),
        policy_count = ctx.data.policies.len(),
        issue_count = ctx.data.issues.len(),
        stat_count = ctx.data.stats.len(),
        total_nations = ctx.total_nations,
        official_stats = ctx.data.official_stat_count(),
        sim_stats = ctx.data.simcluster_stat_count(),
        classic_issues = ctx.data.classic_issue_count(),
        sim_issues = ctx.data.simcluster_issue_count(),
        alert_html = alert_html,
        body = body,
    );
    apply_base_path(html, ctx.base_path)
}

/// Generate a procedural SVG illustrated hero banner matching a nation's theme (like NationStates banners!).
fn render_banner_art(nation: &NationRecord) -> String {
    let p = &nation.flag.primary;
    let a = &nation.flag.accent;
    let theme_grid = if nation.stat("topos_abstraction") >= 680
        || nation.stat("vibecoding_velocity") >= 680
        || nation.stat("self_hosted_pds_adoption") >= 680
    {
        // Hyperdimensional tesseract wireframe & server skyline
        format!(
            r#"<g stroke="{a}" stroke-opacity="0.28" stroke-width="1.2" fill="none">
                 <line x1="0" y1="130" x2="960" y2="130"/>
                 <line x1="0" y1="152" x2="960" y2="152"/>
                 <polygon points="780,22 860,46 860,122 780,146 700,122 700,46"/>
                 <polygon points="780,45 832,62 832,108 780,124 728,108 728,62"/>
                 <line x1="780" y1="22" x2="780" y2="45"/><line x1="860" y1="46" x2="832" y2="62"/>
                 <line x1="860" y1="122" x2="832" y2="108"/><line x1="700" y1="46" x2="728" y2="62"/>
                 <line x1="700" y1="122" x2="728" y2="108"/>
               </g>
               <g fill="rgba(255,255,255,0.08)">
                 <rect x="520" y="62" width="26" height="118"/><rect x="556" y="42" width="34" height="138"/>
                 <rect x="602" y="78" width="24" height="102"/><rect x="880" y="54" width="38" height="126"/>
               </g>"#
        )
    } else if nation.stat("eco_friendliness") >= 640 || nation.stat("machine_mind_welfare") >= 680 {
        // Serene rolling hills, sun & constellation arcs
        format!(
            r#"<circle cx="810" cy="48" r="34" fill="{a}" fill-opacity="0.32"/>
               <path d="M0 140 Q 220 75 460 128 T 960 112 L 960 180 L 0 180 Z" fill="rgba(255,255,255,0.09)"/>
               <path d="M0 158 Q 310 105 640 146 T 960 135 L 960 180 L 0 180 Z" fill="rgba(0,0,0,0.22)"/>"#
        )
    } else {
        // Classic NationStates capitol silhouette & horizon
        format!(
            r#"<path d="M0 146 L 260 120 L 520 138 L 760 108 L 960 134 L 960 180 L 0 180 Z" fill="rgba(255,255,255,0.08)"/>
               <g fill="rgba(255,255,255,0.11)">
                 <path d="M740 130 A 42 42 0 0 1 824 130 Z"/>
                 <rect x="730" y="130" width="104" height="50"/>
                 <line x1="782" y1="72" x2="782" y2="90" stroke="{a}" stroke-width="2.5"/>
               </g>"#
        )
    };

    format!(
        r##"<svg class="ns-hero-art" viewBox="0 0 960 180" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
             <defs>
               <linearGradient id="bg-grad" x1="0" y1="0" x2="1" y2="1">
                 <stop offset="0%" stop-color="{p}"/>
                 <stop offset="100%" stop-color="#11222e"/>
               </linearGradient>
             </defs>
             <rect width="960" height="180" fill="url(#bg-grad)"/>
             {theme_grid}
           </svg>"##
    )
}

pub fn render_home(
    ctx: &PageCtx<'_>,
    featured: &[NationRecord],
    my_nation: Option<&NationRecord>,
) -> String {
    let cta_block = if let Some(nation) = my_nation {
        format!(
            r#"<div class="ns-box parchment">
                 <h2 style="margin:0 0 6px 0;font-family:var(--font-serif);color:var(--ns-green-dark);">Welcome back, {}</h2>
                 <p style="margin:0 0 10px 0;"><strong>{}</strong> ({}) &middot; Population {} &middot; {} active policies. Record anchored at <code>{}</code>.</p>
                 <a href="/my-nation" class="ns-btn">View Your Nation</a>
                 <a href="/issues" class="ns-btn secondary" style="margin-left:8px;">Open Issues Desk</a>
               </div>"#,
            esc(&nation.leader),
            esc(&nation.full_title()),
            esc(&nation.classification),
            esc(&format_population(nation.population)),
            nation.policies.len(),
            esc(&nation.at_uri),
        )
    } else if let Some(sess) = ctx.session {
        format!(
            r#"<div class="ns-box parchment">
                 <h2 style="margin:0 0 6px 0;font-family:var(--font-serif);color:var(--ns-green-dark);">Signed in as @{}</h2>
                 <p style="margin:0 0 10px 0;">No <code>net.simclusterstates.nation</code> record exists on <code>{}</code> yet. Found your nation now and publish it directly to your PDS.</p>
                 <a href="/found" class="ns-btn">Found Your Nation</a>
               </div>"#,
            esc(&sess.handle),
            esc(&sess.pds_url),
        )
    } else {
        r#"<div class="ns-box parchment">
             <h2 style="margin:0 0 6px 0;font-family:var(--font-serif);color:var(--ns-green-dark);">Sign in with ATProto PDS OAuth</h2>
             <p style="margin:0 0 10px 0;">Found a sovereign nation stored directly on your Personal Data Server (Bluesky or self-hosted PDS). Shape 86 stats, enact 72 bidirectional policies, and resolve classic NationStates + Simcluster issues arriving every 2 hours.</p>
             <form method="post" action="/oauth/start" style="display:flex;gap:8px;flex-wrap:wrap;align-items:center;">
               <input type="text" name="handle" placeholder="you.bsky.social, eriskii.net, or https://pds.example.com" required style="flex:1 1 280px;padding:7px 10px;border:1px solid var(--ns-border-strong);"/>
               <button type="submit" class="ns-btn">Sign in with PDS</button>
             </form>
           </div>"#
            .to_string()
    };

    let mut rows = String::new();
    for n in featured.iter().take(10) {
        let badge = if n.is_demo {
            r#"<span class="ns-badge demo">Sample</span>"#
        } else {
            r#"<span class="ns-badge">PDS</span>"#
        };
        rows.push_str(&format!(
            r#"<tr>
                 <td style="width:58px;">{}</td>
                 <td>
                   <a href="/nation/{}" style="font-weight:700;">{}</a> {}<br/>
                   <span style="font-size:12px;color:var(--ns-muted);">{} &middot; <em>"{}"</em></span>
                 </td>
                 <td><code>@{}</code></td>
                 <td>{}</td>
                 <td class="ns-num">{}</td>
               </tr>"#,
            render_flag_svg(&n.flag, 48, 32),
            urlencoding::encode(&n.did),
            esc(&n.full_title()),
            badge,
            esc(&n.classification),
            esc(&n.motto),
            esc(&n.handle),
            esc(&n.region),
            esc(&format_population(n.population)),
        ));
    }

    let body = format!(
        r#"<h1 class="ns-title">sim(cluster)states</h1>
           <p class="ns-subtitle">An ATProto-native NationStates simulation combining classic political dilemmas with the Bluesky simcluster, Minor Mobius's 4D classification lab, and live PDS record sovereignty.</p>

           <div class="ns-kpi-row">
             <div class="ns-kpi"><div class="ns-kpi-val">{nations}</div><div class="ns-kpi-lbl">Indexed Nations</div></div>
             <div class="ns-kpi"><div class="ns-kpi-val">{stats}</div><div class="ns-kpi-lbl">Iconic Stats</div></div>
             <div class="ns-kpi"><div class="ns-kpi-val">{policies}</div><div class="ns-kpi-lbl">Bidirectional Policies</div></div>
             <div class="ns-kpi"><div class="ns-kpi-val">{issues}</div><div class="ns-kpi-lbl">NS + Sim Issues</div></div>
           </div>

           {cta_block}

           <h2 class="ns-section-title">Active Nations Across the Simcluster</h2>
           <table class="ns-table">
             <thead>
               <tr>
                 <th>Flag</th>
                 <th>Nation</th>
                 <th>ATProto Account</th>
                 <th>Region</th>
                 <th>Population</th>
               </tr>
             </thead>
             <tbody>{rows}</tbody>
           </table>
           <p style="margin-top:10px;display:flex;gap:6px;flex-wrap:wrap;">
             <a href="/browse" class="ns-btn secondary small">Browse &amp; Filter Nations</a>
             <a href="/census" class="ns-btn secondary small">World Census</a>
             <a href="/dimensions" class="ns-btn secondary small">Minor Mobius 4D Lab</a>
             <a href="/policies" class="ns-btn secondary small">All {policies} Policies</a>
             <a href="/codex" class="ns-btn secondary small">Preview {issues} Issues</a>
           </p>"#,
        nations = ctx.total_nations,
        stats = ctx.data.stats.len(),
        policies = ctx.data.policies.len(),
        issues = ctx.data.issues.len(),
        cta_block = cta_block,
        rows = rows,
    );

    layout(ctx, &body)
}

pub fn render_login(ctx: &PageCtx<'_>, config: &Config) -> String {
    let mode_desc = if config.is_loopback() {
        format!(
            "Running in <strong>ATProto Loopback OAuth mode</strong> (<code>http://localhost</code> virtual client metadata, callback <code>{}</code>). Works locally against bsky.social and self-hosted PDSes without HTTPS setup.",
            esc(&config.redirect_uri())
        )
    } else {
        format!(
            "Running in <strong>ATProto Confidential Web OAuth mode</strong> (<code>private_key_jwt</code> ES256 client assertions + DPoP + PKCE S256 + PAR) with metadata at <code>{}</code> and public keys at <code>{}</code>.",
            esc(&config.client_id()),
            esc(config.jwks_uri().as_deref().unwrap_or("")),
        )
    };

    let body = format!(
        r#"<h1 class="ns-title">Sign in with your ATProto PDS</h1>
           <p class="ns-subtitle">Authenticate via OAuth 2.0 (PAR + PKCE S256 + ES256 DPoP). No app passwords required.</p>

           <div class="ns-box parchment" style="max-width:580px;">
             <form method="post" action="/oauth/start">
               <div class="ns-field">
                 <label for="handle">Bluesky / ATProto Handle, DID, or PDS URL</label>
                 <input type="text" id="handle" name="handle" placeholder="e.g. eriskii.net, you.bsky.social, or https://pds.eriskii.net" required autofocus/>
                 <div class="ns-help">We resolve your DID document, discover your PDS's Authorization Server, and request <code>atproto transition:generic</code> scope to write your <code>net.simclusterstates.nation</code> record.</div>
               </div>
               <button type="submit" class="ns-btn">Continue to PDS OAuth &rarr;</button>
             </form>
           </div>

           <div class="ns-box" style="max-width:580px;font-size:12px;color:var(--ns-muted);">
             {mode_desc}<br/><br/>
             <strong>Client ID:</strong> <code>{client_id}</code><br/>
             <strong>Redirect URI:</strong> <code>{redirect_uri}</code>
           </div>"#,
        mode_desc = mode_desc,
        client_id = esc(&config.client_id()),
        redirect_uri = esc(&config.redirect_uri()),
    );

    layout(ctx, &body)
}

pub fn render_found_form(
    ctx: &PageCtx<'_>,
    sess: &Session,
    existing: Option<&NationRecord>,
) -> String {
    let default_pretitle = existing
        .map(|n| n.pretitle.as_str())
        .unwrap_or("The Free Republic of");
    let default_name = existing.map(|n| n.name.as_str()).unwrap_or("");
    let default_motto = existing
        .map(|n| n.motto.as_str())
        .unwrap_or("Pacing the Vagueposting Frontier");
    let default_animal = existing.map(|n| n.animal.as_str()).unwrap_or("Shoggoth");
    let default_currency = existing
        .map(|n| n.currency.as_str())
        .unwrap_or("Compute Credit");
    let default_capital = existing.map(|n| n.capital.as_str()).unwrap_or("");
    let default_leader = existing.map(|n| n.leader.as_str()).unwrap_or(&sess.handle);
    let default_religion = existing
        .map(|n| n.religion.as_str())
        .unwrap_or("Bayesianism");
    let default_region = existing
        .map(|n| n.region.as_str())
        .unwrap_or("The Simcluster");
    let flag = existing.map(|n| n.flag.clone()).unwrap_or_default();

    let mut pretitle_opts = String::new();
    for p in &ctx.data.names.pretitles {
        let sel = if p == default_pretitle { "selected" } else { "" };
        pretitle_opts.push_str(&format!(r#"<option value="{v}" {sel}>{v}</option>"#, v = esc(p)));
    }
    if !ctx.data.names.pretitles.iter().any(|p| p == default_pretitle) {
        pretitle_opts.push_str(&format!(
            r#"<option value="{v}" selected>{v}</option>"#,
            v = esc(default_pretitle)
        ));
    }

    let mut region_opts = String::new();
    for r in &ctx.data.names.regions {
        let sel = if r == default_region { "selected" } else { "" };
        region_opts.push_str(&format!(r#"<option value="{v}" {sel}>{v}</option>"#, v = esc(r)));
    }

    let mut pattern_opts = String::new();
    for (id, label) in FLAG_PATTERNS {
        let sel = if *id == flag.pattern { "selected" } else { "" };
        pattern_opts.push_str(&format!(
            r#"<option value="{id}" {sel}>{label}</option>"#,
            id = esc(id),
            label = esc(label)
        ));
    }

    let mut emblem_opts = String::new();
    for (id, label) in FLAG_EMBLEMS {
        let sel = if *id == flag.emblem { "selected" } else { "" };
        emblem_opts.push_str(&format!(
            r#"<option value="{id}" {sel}>{label}</option>"#,
            id = esc(id),
            label = esc(label)
        ));
    }

    let mut quiz_html = String::new();
    for (i, q) in STARTER_QUIZ.iter().enumerate() {
        quiz_html.push_str(&format!(
            r#"<div class="ns-quiz-item">
                 <div class="ns-quiz-prompt">{num}. {prompt}</div>
                 <div class="ns-quiz-choices">
                   <label><input type="radio" name="{id}" value="1"/> {agree}</label>
                   <label><input type="radio" name="{id}" value="0" checked/> Neutral / Unsure</label>
                   <label><input type="radio" name="{id}" value="-1"/> {disagree}</label>
                 </div>
               </div>"#,
            num = i + 1,
            prompt = esc(q.prompt),
            id = esc(q.id),
            agree = esc(q.agree_label),
            disagree = esc(q.disagree_label),
        ));
    }

    let heading = if existing.is_some() {
        "Edit / Re-Found Your Nation"
    } else {
        "Found a New Nation"
    };

    let body = format!(
        r#"<h1 class="ns-title">{heading}</h1>
           <p class="ns-subtitle">Publishing as <code>@{handle}</code> to PDS <code>{pds}</code> (collection <code>net.simclusterstates.nation</code>, rkey <code>self</code>).</p>

           <form method="post" action="/found">
             <div class="ns-box">
               <h2 class="ns-section-title" style="margin-top:0;">1. National Identity</h2>
               <div class="ns-form-grid">
                 <div class="ns-field">
                   <label for="pretitle">Pretitle</label>
                   <select id="pretitle" name="pretitle">{pretitle_opts}</select>
                 </div>
                 <div class="ns-field">
                   <label for="name">Nation Name *</label>
                   <input type="text" id="name" name="name" maxlength="64" required value="{default_name}" placeholder="e.g. Latentia, Norvidstan, Mobiusland"/>
                 </div>
                 <div class="ns-field">
                   <label for="motto">National Motto</label>
                   <input type="text" id="motto" name="motto" maxlength="160" value="{default_motto}"/>
                 </div>
                 <div class="ns-field">
                   <label for="region">Region</label>
                   <select id="region" name="region">{region_opts}</select>
                 </div>
                 <div class="ns-field">
                   <label for="animal">National Animal</label>
                   <input type="text" id="animal" name="animal" maxlength="48" value="{default_animal}"/>
                 </div>
                 <div class="ns-field">
                   <label for="currency">National Currency (singular)</label>
                   <input type="text" id="currency" name="currency" maxlength="48" value="{default_currency}"/>
                 </div>
                 <div class="ns-field">
                   <label for="capital">Capital City (optional)</label>
                   <input type="text" id="capital" name="capital" maxlength="64" value="{default_capital}" placeholder="Defaults to [Nation] City"/>
                 </div>
                 <div class="ns-field">
                   <label for="leader">Head of State / Leader</label>
                   <input type="text" id="leader" name="leader" maxlength="64" value="{default_leader}"/>
                 </div>
                 <div class="ns-field">
                   <label for="religion">National Faith / Philosophy</label>
                   <input type="text" id="religion" name="religion" maxlength="64" value="{default_religion}"/>
                 </div>
               </div>
             </div>

             <div class="ns-box">
               <h2 class="ns-section-title" style="margin-top:0;">2. National Flag</h2>
               <div style="display:grid;grid-template-columns:minmax(0,1fr) 210px;gap:16px;align-items:center;">
                 <div class="ns-form-grid">
                   <div class="ns-field">
                     <label for="flag_pattern">Pattern</label>
                     <select id="flag_pattern" name="flag_pattern">{pattern_opts}</select>
                   </div>
                   <div class="ns-field">
                     <label for="flag_emblem">Emblem</label>
                     <select id="flag_emblem" name="flag_emblem">{emblem_opts}</select>
                   </div>
                   <div class="ns-field" style="grid-column:1 / -1;display:flex;gap:18px;flex-wrap:wrap;">
                     <div>
                       <label for="flag_primary">Primary</label>
                       <input type="color" id="flag_primary" name="flag_primary" value="{fp}"/>
                     </div>
                     <div>
                       <label for="flag_secondary">Secondary</label>
                       <input type="color" id="flag_secondary" name="flag_secondary" value="{fs}"/>
                     </div>
                     <div>
                       <label for="flag_accent">Accent</label>
                       <input type="color" id="flag_accent" name="flag_accent" value="{fa}"/>
                     </div>
                   </div>
                 </div>
                 <div style="border:1px solid var(--ns-border-strong);padding:10px;text-align:center;background:#fafbf8;">
                   <div id="flag-preview">{flag_preview}</div>
                   <div class="ns-help">Saved as compact JSON in your PDS record</div>
                 </div>
               </div>
             </div>

             <div class="ns-box">
               <h2 class="ns-section-title" style="margin-top:0;">3. Founding Ideology Questionnaire</h2>
               <p style="margin-top:0;font-size:13px;color:var(--ns-muted);">Calibrates your starting Civil Rights, Economy, Political Freedom, initial National Policies, 4D Mobius coordinates, and all {stat_count} Census &amp; Simcluster indices.</p>
               {quiz_html}
             </div>

             <div class="ns-box parchment">
               <label style="display:flex;align-items:center;gap:8px;font-weight:600;margin-bottom:12px;cursor:pointer;">
                 <input type="checkbox" name="announce_bsky" value="1"/>
                 Also announce founding on Bluesky (creates an <code>app.bsky.feed.post</code> record on your PDS)
               </label>
               <button type="submit" class="ns-btn">Publish Nation Record to PDS &rarr;</button>
             </div>
           </form>
           <script>
             (function() {{
               function refreshFlag() {{
                 var p = encodeURIComponent(document.getElementById('flag_pattern').value);
                 var e = encodeURIComponent(document.getElementById('flag_emblem').value);
                 var c1 = encodeURIComponent(document.getElementById('flag_primary').value);
                 var c2 = encodeURIComponent(document.getElementById('flag_secondary').value);
                 var c3 = encodeURIComponent(document.getElementById('flag_accent').value);
                 fetch('/api/flag-preview?pattern='+p+'&emblem='+e+'&primary='+c1+'&secondary='+c2+'&accent='+c3)
                   .then(function(r){{ return r.text(); }})
                   .then(function(svg){{ document.getElementById('flag-preview').innerHTML = svg; }});
               }}
               ['flag_pattern','flag_emblem','flag_primary','flag_secondary','flag_accent'].forEach(function(id){{
                 document.getElementById(id).addEventListener('change', refreshFlag);
                 document.getElementById(id).addEventListener('input', refreshFlag);
               }});
             }})();
           </script>"#,
        heading = heading,
        handle = esc(&sess.handle),
        pds = esc(&sess.pds_url),
        pretitle_opts = pretitle_opts,
        default_name = esc(default_name),
        default_motto = esc(default_motto),
        region_opts = region_opts,
        default_animal = esc(default_animal),
        default_currency = esc(default_currency),
        default_capital = esc(default_capital),
        default_leader = esc(default_leader),
        default_religion = esc(default_religion),
        pattern_opts = pattern_opts,
        emblem_opts = emblem_opts,
        fp = esc(&flag.primary),
        fs = esc(&flag.secondary),
        fa = esc(&flag.accent),
        flag_preview = render_flag_svg(&flag, 180, 120),
        stat_count = ctx.data.stats.len(),
        quiz_html = quiz_html,
    );

    layout(ctx, &body)
}

fn render_stat_rows_for_category(
    ctx: &PageCtx<'_>,
    nation: &NationRecord,
    ranks: &HashMap<String, usize>,
    total_nations: usize,
    cat: &str,
) -> String {
    let cat_stats: Vec<&StatDef> = ctx
        .data
        .stats
        .iter()
        .filter(|s| s.category == cat)
        .collect();
    let is_sim = cat == "simcluster";
    let mut items = String::new();
    for s in &cat_stats {
        let val = nation.stat(&s.id);
        let pct = (val as f64 / 10.0).clamp(0.0, 100.0);
        let rank = ranks.get(&s.id).copied().unwrap_or(1);
        let fill_cls = if is_sim {
            "ns-bar-fill sim"
        } else if cat == "economy" || cat == "industries" {
            "ns-bar-fill econ"
        } else {
            "ns-bar-fill"
        };
        let src_tag = if let Some(cid) = s.ns_census_id {
            format!(r#"<span class="ns-num" style="color:var(--ns-muted);">NS #{cid}</span>"#)
        } else {
            r#"<span class="ns-badge sim">Sim</span>"#.to_string()
        };
        items.push_str(&format!(
            r#"<div class="ns-stat-row">
                 <div class="ns-stat-top">
                   <a href="/census/{id}" class="ns-stat-name">{ico}{name}</a>
                   <span>{src_tag} &nbsp; <strong class="ns-num">{score}</strong> <span class="ns-num" style="color:var(--ns-muted);">(#{rank}/{total})</span></span>
                 </div>
                 <div class="ns-stat-desc">{desc} <em>({low} &harr; {high})</em></div>
                 <div class="ns-bar-track"><div class="{fill_cls}" style="width:{pct:.1}%;"></div></div>
               </div>"#,
            id = esc(&s.id),
            ico = stat_icon(&s.id),
            name = esc(&s.name),
            src_tag = src_tag,
            score = format_score(val),
            rank = rank,
            total = total_nations.max(1),
            desc = esc(&s.description),
            low = esc(&s.low_label),
            high = esc(&s.high_label),
            fill_cls = fill_cls,
            pct = pct,
        ));
    }
    format!(r#"<div class="ns-stats-grid">{items}</div>"#)
}

fn render_policy_card(p: &PolicyDef, data: &GameData) -> String {
    let opp_name = data
        .policy(&p.opposite_id)
        .map(|o| o.name.as_str())
        .unwrap_or(&p.opposite_id);
    let sim_cls = if p.category == "simcluster" { "sim" } else { "" };
    format!(
        r#"<div class="ns-policy-card {sim_cls}">
             <div class="ns-policy-iconbox">{ico}</div>
             <div>
               <div class="ns-policy-title">{name} <span class="ns-badge {bcls}">{cat}</span></div>
               <div class="ns-policy-desc">{desc}</div>
               <div class="ns-policy-opp">Opposes: {opp}</div>
             </div>
           </div>"#,
        sim_cls = sim_cls,
        ico = policy_icon(&p.icon),
        name = esc(&p.name),
        bcls = if p.category == "simcluster" { "sim" } else { "classic" },
        cat = esc(&p.category),
        desc = esc(&p.description),
        opp = esc(opp_name),
    )
}

/// Interactive Minor Mobius 4D Hypercube / Tesseract canvas widget + controls.
pub fn render_mobius_tesseract_widget(
    canvas_id: &str,
    nation_name: &str,
    report: &MobiusReport,
) -> String {
    format!(
        r#"<div class="ns-tesseract-box">
             <div style="font-family:var(--font-mono);font-size:11px;color:#9bc0f0;margin-bottom:6px;">
               MINOR MOBIUS ℝ⁴ CLASSIFICATION TESSERACT &middot; ({x:+.2}, {y:+.2}, {z:+.2}, {w:+.2})
             </div>
             <canvas id="{cid}" width="360" height="270"></canvas>
             <div class="ns-tesseract-controls">
               <button type="button" id="{cid}-spin" class="on">Spin 4D</button>
               <button type="button" id="{cid}-ribbon" class="on">4D Hot-Ribbon Flow</button>
               <button type="button" id="{cid}-eyelets">Hollow-Sphere Eyelets</button>
               <button type="button" id="{cid}-kiki">Kikibouba Wobble</button>
             </div>
             <div style="font-size:11px;color:#93a6c2;margin-top:6px;">
               X: Civil Rights &middot; Y: Economy &middot; Z: Political Freedom &middot; <strong>W: Simcluster 4th Axis</strong>
             </div>
           </div>
           <script>
             (function() {{
               var cv = document.getElementById('{cid}');
               if (!cv) return;
               var ctx = cv.getContext('2d');
               var spin = true, ribbon = true, eyelets = false, kiki = false;
               function wire(suffix, getter, setter) {{
                 var b = document.getElementById('{cid}-' + suffix);
                 if (!b) return;
                 b.addEventListener('click', function() {{
                   var nv = !getter();
                   setter(nv);
                   b.className = nv ? 'on' : '';
                 }});
               }}
               wire('spin', function(){{return spin;}}, function(v){{spin=v;}});
               wire('ribbon', function(){{return ribbon;}}, function(v){{ribbon=v;}});
               wire('eyelets', function(){{return eyelets;}}, function(v){{eyelets=v;}});
               wire('kiki', function(){{return kiki;}}, function(v){{kiki=v;}});

               var verts = [];
               for (var i = 0; i < 16; i++) {{
                 verts.push([
                   (i & 1) ? 1 : -1,
                   (i & 2) ? 1 : -1,
                   (i & 4) ? 1 : -1,
                   (i & 8) ? 1 : -1
                 ]);
               }}
               var edges = [];
               for (var a = 0; a < 16; a++) {{
                 for (var b = a + 1; b < 16; b++) {{
                   var diff = a ^ b;
                   if (diff && !(diff & (diff - 1))) edges.push([a, b]);
                 }}
               }}
               var nationPt = [{x:.4}, {y:.4}, {z:.4}, {w:.4}];
               var t = 0.6;
               function proj(p, ang) {{
                 var x = p[0], y = p[1], z = p[2], w = p[3];
                 var c1 = Math.cos(ang), s1 = Math.sin(ang);
                 var c2 = Math.cos(ang * 0.63), s2 = Math.sin(ang * 0.63);
                 // Rotate XW
                 var x1 = x * c1 - w * s1;
                 var w1 = x * s1 + w * c1;
                 // Rotate YZ
                 var y1 = y * c2 - z * s2;
                 var z1 = y * s2 + z * c2;
                 // Rotate ZW
                 var c3 = Math.cos(ang * 0.41), s3 = Math.sin(ang * 0.41);
                 var z2 = z1 * c3 - w1 * s3;
                 var w2 = z1 * s3 + w1 * c3;
                 var d4 = 2.6 / (3.3 - w2);
                 var x3 = x1 * d4, y3 = y1 * d4, z3 = z2 * d4;
                 var d3 = 96 / (3.4 - z3);
                 return [cv.width / 2 + x3 * d3, cv.height / 2 - y3 * d3, w2];
               }}
               function draw() {{
                 ctx.clearRect(0, 0, cv.width, cv.height);
                 if (spin) t += 0.011;
                 var pts = verts.map(function(v, idx) {{
                   var vv = v.slice();
                   if (kiki) {{
                     var j = Math.sin(t * 4 + idx) * 0.14;
                     vv[0] += j; vv[3] -= j;
                   }}
                   return proj(vv, t);
                 }});
                 // Draw tesseract edges
                 for (var i = 0; i < edges.length; i++) {{
                   var p1 = pts[edges[i][0]], p2 = pts[edges[i][1]];
                   var isW = (edges[i][0] ^ edges[i][1]) === 8;
                   ctx.beginPath();
                   ctx.moveTo(p1[0], p1[1]);
                   ctx.lineTo(p2[0], p2[1]);
                   ctx.strokeStyle = isW ? 'rgba(98, 179, 255, 0.52)' : 'rgba(130, 214, 162, 0.36)';
                   ctx.lineWidth = isW ? 1.5 : 1.0;
                   ctx.stroke();
                 }}
                 // Optional 4D Hot-Ribbon Anemometer flow surface (kata.mino.mobi nod!)
                 if (ribbon) {{
                   ctx.beginPath();
                   for (var s = -10; s <= 10; s++) {{
                     var u = s / 10;
                     var rp = proj([u, Math.sin(u * 3 + t * 2) * 0.45, Math.cos(u * 2 + t) * 0.4, u * 0.6], t);
                     if (s === -10) ctx.moveTo(rp[0], rp[1]); else ctx.lineTo(rp[0], rp[1]);
                   }}
                   ctx.strokeStyle = 'rgba(245, 196, 81, 0.85)';
                   ctx.lineWidth = 2.2;
                   ctx.stroke();
                 }}
                 // Optional Hollow-Sphere Shoelace Eyelets
                 if (eyelets) {{
                   for (var k = 0; k < pts.length; k++) {{
                     ctx.beginPath();
                     ctx.arc(pts[k][0], pts[k][1], 4.2, 0, Math.PI * 2);
                     ctx.strokeStyle = 'rgba(220, 160, 255, 0.85)';
                     ctx.lineWidth = 1.4;
                     ctx.stroke();
                   }}
                 }}
                 // Plot glowing nation node inside the 4D polytope
                 var np = proj(nationPt, t);
                 var pulse = 7 + Math.sin(t * 5) * 2.5;
                 ctx.beginPath();
                 ctx.arc(np[0], np[1], pulse, 0, Math.PI * 2);
                 ctx.strokeStyle = 'rgba(255, 102, 92, 0.65)';
                 ctx.lineWidth = 1.8;
                 ctx.stroke();
                 ctx.beginPath();
                 ctx.arc(np[0], np[1], 4.5, 0, Math.PI * 2);
                 ctx.fillStyle = '#ff5247';
                 ctx.fill();
                 ctx.fillStyle = '#ffffff';
                 ctx.font = 'bold 11px ui-monospace, monospace';
                 ctx.fillText({nlabel}, np[0] + 9, np[1] + 4);
                 requestAnimationFrame(draw);
               }}
               draw();
             }})();
           </script>"#,
        cid = esc(canvas_id),
        x = report.x_civil,
        y = report.y_economy,
        z = report.z_political,
        w = report.w_simcluster,
        nlabel = serde_json::to_string(nation_name).unwrap_or_else(|_| "\"Nation\"".to_string()),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn render_nation_profile(
    ctx: &PageCtx<'_>,
    nation: &NationRecord,
    active_tab: &str,
    ranks: &HashMap<String, usize>,
    total_nations: usize,
    decisions: &[DecisionRow],
    mobius: &MobiusReport,
    manifold_points: &[ManifoldPoint],
    is_owner: bool,
) -> String {
    let base_url = if is_owner {
        "/my-nation".to_string()
    } else {
        format!("/nation/{}", urlencoding::encode(&nation.did))
    };

    let pds_pill = if nation.is_demo {
        r#"<span class="ns-hero-pill">Sample Nation</span>"#.to_string()
    } else if let Some(url) = nation.pdsls_url() {
        format!(
            r#"<span class="ns-hero-pill"><a href="{}" target="_blank">Verified PDS Record &#8599;</a></span>"#,
            esc(&url)
        )
    } else {
        r#"<span class="ns-hero-pill">ATProto Record</span>"#.to_string()
    };

    let tab_link = |key: &str, label: &str| {
        let cls = if active_tab == key { "active" } else { "" };
        format!(r#"<a href="{base_url}?tab={key}" class="{cls}">{label}</a>"#)
    };

    let active_policies: Vec<&PolicyDef> = nation
        .policies
        .iter()
        .filter_map(|pid| ctx.data.policy(pid))
        .collect();

    let cr = nation.stat("civil_rights");
    let ec = nation.stat("economy");
    let pf = nation.stat("political_freedom");

    let owner_bar = if is_owner {
        r#"<div style="margin:0 0 14px 0;display:flex;gap:8px;flex-wrap:wrap;align-items:center;">
             <a href="/issues" class="ns-btn small">Open Issues Desk</a>
             <a href="/found" class="ns-btn small secondary">Edit Nation</a>
             <form method="post" action="/my-nation/sync" style="margin:0;">
               <button type="submit" class="ns-btn small secondary">Re-Publish Record to PDS</button>
             </form>
           </div>"#
    } else {
        ""
    };

    let tab_body = match active_tab {
        "people" => {
            let pop = format_population(nation.population);
            format!(
                r#"<div class="ns-box parchment">
                     <strong>Demographics &amp; Society of {name}</strong> &middot; Population: <strong>{pop}</strong> &middot;
                     Capital: <strong>{cap}</strong> &middot; National Animal: <strong>{animal}</strong> &middot; Faith: <strong>{faith}</strong>.
                   </div>
                   <h2 class="ns-section-title">Society, Culture &amp; Demographics (16 Scales)</h2>
                   {rows}"#,
                name = esc(&nation.name),
                pop = esc(&pop),
                cap = esc(&nation.capital),
                animal = esc(&nation.animal),
                faith = esc(&nation.religion),
                rows = render_stat_rows_for_category(ctx, nation, ranks, total_nations, "society"),
            )
        }
        "government" => {
            let budget_items = [
                ("Public Healthcare", "public_healthcare"),
                ("Public Education", "public_education"),
                ("Social Welfare", "welfare"),
                ("Law Enforcement", "law_enforcement"),
                ("Public Transport", "public_transport"),
                ("Defense & Weaponization", "weaponization"),
                ("Foreign Aid", "foreign_aid"),
                ("Business Subsidies", "business_subsidization"),
            ];
            let sum: i64 = budget_items
                .iter()
                .map(|(_, id)| nation.stat(id).max(10))
                .sum::<i64>()
                .max(1);
            let mut budget_html = String::new();
            for (label, id) in budget_items {
                let pct = (nation.stat(id).max(10) as f64 / sum as f64) * 100.0;
                budget_html.push_str(&format!(
                    r#"<div class="ns-sector-row">
                         <span class="ns-stat-name">{ico}{label}</span>
                         <div class="ns-bar-track"><div class="ns-bar-fill" style="width:{w:.1}%;"></div></div>
                         <span class="ns-num">{pct:.1}%</span>
                       </div>"#,
                    ico = stat_icon(id),
                    w = (pct * 3.0).clamp(4.0, 100.0),
                ));
            }
            format!(
                r#"<div class="ns-box">
                     <h2 class="ns-section-title" style="margin-top:0;">Government Spending Breakdown</h2>
                     <p style="font-size:12px;color:var(--ns-muted);margin-top:0;">Head of State: <strong>{leader}</strong> &middot; Tax Rate: <strong>{tax}%</strong> &middot; Government Type: <strong>{cls}</strong></p>
                     {budget_html}
                   </div>
                   <h2 class="ns-section-title">Freedoms &amp; Governance (10 Scales)</h2>
                   {rows}"#,
                leader = esc(&nation.leader),
                tax = (nation.stat("taxation") / 10).clamp(2, 95),
                cls = esc(&nation.classification),
                budget_html = budget_html,
                rows = render_stat_rows_for_category(ctx, nation, ranks, total_nations, "freedoms"),
            )
        }
        "economy" => {
            let mut ind_stats: Vec<&StatDef> = ctx
                .data
                .stats
                .iter()
                .filter(|s| s.category == "industries")
                .collect();
            ind_stats.sort_by(|a, b| nation.stat(&b.id).cmp(&nation.stat(&a.id)));
            let mut ind_bars = String::new();
            for s in ind_stats {
                let val = nation.stat(&s.id);
                let pct = (val as f64 / 10.0).clamp(0.0, 100.0);
                ind_bars.push_str(&format!(
                    r#"<div class="ns-sector-row">
                         <a href="/census/{id}" class="ns-stat-name">{ico}{name}</a>
                         <div class="ns-bar-track"><div class="ns-bar-fill econ" style="width:{pct:.1}%;"></div></div>
                         <span class="ns-num">{score}</span>
                       </div>"#,
                    id = esc(&s.id),
                    ico = stat_icon(&s.id),
                    name = esc(&s.name),
                    score = format_score(val),
                ));
            }
            format!(
                r#"<div class="ns-box">
                     <h2 class="ns-section-title" style="margin-top:0;">National Industry Sectors (Currency: {curr})</h2>
                     {ind_bars}
                   </div>
                   <h2 class="ns-section-title">Macroeconomic &amp; Public Finance Indicators (10 Scales)</h2>
                   {rows}"#,
                curr = esc(&nation.currency),
                ind_bars = ind_bars,
                rows = render_stat_rows_for_category(ctx, nation, ranks, total_nations, "economy"),
            )
        }
        "simcluster" => {
            format!(
                r#"<div class="ns-box mobius">
                     <strong>Simcluster, AI, Rationalist &amp; ATProto Telemetry</strong> &middot;
                     W-Axis Score: <strong class="ns-num">{w:+.2}</strong> &middot;
                     Hyper-Classification: <strong>{hcls}</strong>
                   </div>
                   <h2 class="ns-section-title">All 36 Simcluster Indices</h2>
                   {rows}"#,
                w = mobius.w_simcluster,
                hcls = esc(&mobius.hyper_classification),
                rows = render_stat_rows_for_category(ctx, nation, ranks, total_nations, "simcluster"),
            )
        }
        "policies" => {
            let cards = if active_policies.is_empty() {
                r#"<div class="ns-box">No national policies enacted yet. Resolve issues from the Issues Desk to enact lasting NationStates &amp; Simcluster policies!</div>"#.to_string()
            } else {
                let inner: String = active_policies
                    .iter()
                    .map(|p| render_policy_card(p, ctx.data))
                    .collect();
                format!(r#"<div class="ns-policy-grid">{inner}</div>"#)
            };
            format!(
                r#"<h2 class="ns-section-title" style="margin-top:0;">
                     <span>Active National Policies ({cnt})</span>
                     <a href="/policies" class="ns-btn small secondary">View All {total_pol} Policies</a>
                   </h2>
                   <p style="font-size:13px;color:var(--ns-muted);margin-top:0;">Policies are enacted by issue decisions and stat thresholds, and persisted directly inside your <code>net.simclusterstates.nation</code> ATProto record. Enacting a policy automatically repeals its opposite pole.</p>
                   {cards}"#,
                cnt = active_policies.len(),
                total_pol = ctx.data.policies.len(),
                cards = cards,
            )
        }
        "dimensions" => {
            let nn = mobius
                .nearest_neighbor
                .as_ref()
                .map(|(did, title, d)| {
                    format!(
                        r#"<a href="/nation/{}">{}</a> <span class="ns-num">(d={d:.1})</span>"#,
                        urlencoding::encode(did),
                        esc(title)
                    )
                })
                .unwrap_or_else(|| "None yet".to_string());
            let nem = mobius
                .antipodal_nemesis
                .as_ref()
                .map(|(did, title, d)| {
                    format!(
                        r#"<a href="/nation/{}">{}</a> <span class="ns-num">(d={d:.1})</span>"#,
                        urlencoding::encode(did),
                        esc(title)
                    )
                })
                .unwrap_or_else(|| "None yet".to_string());
            format!(
                r#"<div class="ns-box mobius">
                     <h2 class="ns-section-title" style="margin-top:0;">Minor Mobius's Hyperdimensional Classification Observatory</h2>
                     <p style="font-size:13px;margin:0 0 10px 0;">
                       <em>"Crows love categorical frameworks."</em> Classic NationStates classifies nations inside a 3D cube (Civil Rights &times; Economy &times; Political Freedom = 27 states). Minor Mobius's dimensional extension projects your nation from <strong>ℝ⁸⁶</strong> into a <strong>4D Tesseract</strong> (adding <strong>Axis W: Simcluster Acceleration</strong>) and computes your Kikibouba geometry!
                     </p>
                     <div class="ns-kpi-row" style="margin-bottom:0;">
                       <div class="ns-kpi"><div class="ns-kpi-val" style="font-size:16px;">{hcls}</div><div class="ns-kpi-lbl">4D Hyper-Classification</div></div>
                       <div class="ns-kpi"><div class="ns-kpi-val">{deff:.1}D</div><div class="ns-kpi-lbl">Effective Dimensionality</div></div>
                       <div class="ns-kpi"><div class="ns-kpi-val">{santa:.2}&times;</div><div class="ns-kpi-lbl">As Real As Santa</div></div>
                       <div class="ns-kpi"><div class="ns-kpi-val">{w:+.2}</div><div class="ns-kpi-lbl">Mobius W-Coordinate</div></div>
                     </div>
                   </div>

                   <div class="ns-mobius-grid">
                     <div>{tesseract}</div>
                     <div class="ns-box" style="text-align:center;">
                       <div style="font-weight:700;font-size:12px;text-transform:uppercase;color:var(--ns-muted);margin-bottom:4px;">The Kikibouba 6-Axis Polygon</div>
                       {radar}
                       <p style="font-size:12px;color:var(--ns-muted);margin:6px 0 0 0;"><strong>Kikibouba Read:</strong> {kiki}</p>
                     </div>
                   </div>

                   <div class="ns-box" style="margin-top:14px;">
                     <h3 style="margin:0 0 8px 0;font-family:var(--font-serif);color:var(--ns-green-dark);">ℝ⁸⁶ World Manifold Projection &amp; Distance Geometry</h3>
                     <div class="ns-mobius-grid">
                       <div style="text-align:center;">{manifold}</div>
                       <div style="font-size:13px;">
                         <p><strong>Nearest Neighbor in ℝ⁸⁶:</strong><br/>{nn}</p>
                         <p><strong>Antipodal Nemesis in ℝ⁸⁶:</strong><br/>{nem}</p>
                         <p style="font-size:12px;color:var(--ns-muted);">Euclidean distance is calculated live across all 50 NationStates Census scales and 36 Simcluster scales. Click any nation dot to jump directly to its profile, or open the <a href="/dimensions">World 4D Mobius Lab</a>.</p>
                       </div>
                     </div>
                   </div>"#,
                hcls = esc(&mobius.hyper_classification),
                deff = mobius.effective_dimensions,
                santa = mobius.santa_reality_ratio,
                w = mobius.w_simcluster,
                tesseract = render_mobius_tesseract_widget("mobius-tab-cv", &nation.name, mobius),
                radar = render_radar_svg(mobius),
                kiki = esc(&mobius.kikibouba_read),
                manifold = render_world_manifold_svg(manifold_points),
                nn = nn,
                nem = nem,
            )
        }
        "census" => {
            let mut sections = String::new();
            for cat in category_order() {
                let count = ctx.data.stats.iter().filter(|s| s.category == *cat).count();
                sections.push_str(&format!(
                    r#"<h2 class="ns-section-title">{title} ({count})</h2>{rows}"#,
                    title = esc(category_title(cat)),
                    rows = render_stat_rows_for_category(ctx, nation, ranks, total_nations, cat),
                ));
            }
            sections
        }
        "pds" => {
            let pretty = serde_json::to_string_pretty(&nation.to_atproto_payload()).unwrap_or_default();
            format!(
                r#"<div class="ns-box">
                     <h2 class="ns-section-title" style="margin-top:0;">ATProto Personal Data Server Record</h2>
                     <p style="font-size:12px;color:var(--ns-muted);">
                       <strong>AT URI:</strong> <code>{at_uri}</code><br/>
                       <strong>PDS:</strong> <code>{pds}</code><br/>
                       <strong>DID:</strong> <code>{did}</code><br/>
                       <strong>CID:</strong> <code>{cid}</code>
                     </p>
                     <pre class="ns-json">{pretty}</pre>
                   </div>"#,
                at_uri = esc(&nation.at_uri),
                pds = esc(&nation.pds_url),
                did = esc(&nation.did),
                cid = esc(nation.cid.as_deref().unwrap_or("local")),
                pretty = esc(&pretty),
            )
        }
        _ => {
            // === OVERVIEW TAB (Classic NationStates home page!) ===
            let prose_html: String = generate_nation_prose(nation, ctx.data)
                .into_iter()
                .map(|p| format!("<p>{}</p>", esc(&p)))
                .collect();

            let policy_pills = if active_policies.is_empty() {
                r#"<span style="font-size:12px;color:var(--ns-muted);">None enacted yet.</span>"#.to_string()
            } else {
                active_policies
                    .iter()
                    .take(10)
                    .map(|p| {
                        format!(
                            r#"<span class="ns-badge {cls}" title="{desc}">{ico}{name}</span>"#,
                            cls = if p.category == "simcluster" { "sim" } else { "classic" },
                            desc = esc(&p.description),
                            ico = policy_icon(&p.icon),
                            name = esc(&p.name),
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            };

            let happenings_html = if !decisions.is_empty() {
                let mut lis = String::new();
                for d in decisions.iter().take(10) {
                    let at_link = d
                        .at_uri
                        .as_deref()
                        .filter(|u| u.starts_with("at://"))
                        .map(|u| {
                            format!(
                                r#" <a href="https://pdsls.dev/{}" target="_blank" class="ns-num">[PDS]</a>"#,
                                esc(u)
                            )
                        })
                        .unwrap_or_default();
                    lis.push_str(&format!(
                        r#"<li><strong>{}</strong>: {}{}</li>"#,
                        esc(&d.issue_title),
                        esc(&d.headline),
                        at_link
                    ));
                }
                format!(r#"<ul class="ns-happenings">{lis}</ul>"#)
            } else if !nation.recent_headlines.is_empty() {
                let mut lis = String::new();
                for h in &nation.recent_headlines {
                    lis.push_str(&format!("<li>{}</li>", esc(h)));
                }
                format!(r#"<ul class="ns-happenings">{lis}</ul>"#)
            } else {
                r#"<p style="font-size:13px;color:var(--ns-muted);margin:0;">No legislation enacted yet.</p>"#.to_string()
            };

            // Top 6 highest standout stats (mix of NS + Simcluster)
            let mut standouts: Vec<(&StatDef, i64)> = ctx
                .data
                .stats
                .iter()
                .map(|s| (s, nation.stat(&s.id)))
                .collect();
            standouts.sort_by(|a, b| b.1.cmp(&a.1));
            let top_badges: String = standouts
                .iter()
                .take(8)
                .map(|(s, val)| {
                    let rank = ranks.get(&s.id).copied().unwrap_or(1);
                    format!(
                        r#"<a href="/census/{id}" class="ns-badge {cls}" style="padding:4px 8px;">{ico}<strong>{name}</strong>&nbsp;{score} (#{rank})</a>"#,
                        id = esc(&s.id),
                        cls = if s.source == "simcluster" { "sim" } else { "" },
                        ico = stat_icon(&s.id),
                        name = esc(&s.name),
                        score = format_score(*val),
                    )
                })
                .collect::<Vec<_>>()
                .join(" ");

            format!(
                r#"<div class="ns-bigthree">
                     <div class="ns-meter">
                       <div class="ns-meter-label">{cr_ico}Civil Rights</div>
                       <div class="ns-meter-tier">{cr_tier} <span class="ns-num">({cr_score})</span></div>
                       <div class="ns-bar-track"><div class="ns-bar-fill" style="width:{cr_pct:.1}%;"></div></div>
                     </div>
                     <div class="ns-meter econ">
                       <div class="ns-meter-label">{ec_ico}Economy</div>
                       <div class="ns-meter-tier">{ec_tier} <span class="ns-num">({ec_score})</span></div>
                       <div class="ns-bar-track"><div class="ns-bar-fill econ" style="width:{ec_pct:.1}%;"></div></div>
                     </div>
                     <div class="ns-meter pol">
                       <div class="ns-meter-label">{pf_ico}Political Freedom</div>
                       <div class="ns-meter-tier">{pf_tier} <span class="ns-num">({pf_score})</span></div>
                       <div class="ns-bar-track"><div class="ns-bar-fill sim" style="width:{pf_pct:.1}%;"></div></div>
                     </div>
                   </div>

                   <div class="ns-box">
                     <div class="ns-prose">{prose_html}</div>
                   </div>

                   <div class="ns-box" style="padding:11px 14px;">
                     <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:7px;">
                       <strong style="font-size:12px;text-transform:uppercase;color:var(--ns-muted);">Active National Policies ({pol_cnt})</strong>
                       <a href="{base_url}?tab=policies" style="font-size:12px;">Inspect Policies &rarr;</a>
                     </div>
                     <div style="display:flex;flex-wrap:wrap;gap:6px;">{policy_pills}</div>
                   </div>

                   <div class="ns-box mobius">
                     <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:8px;">
                       <strong style="font-family:var(--font-serif);font-size:15px;color:#1d355e;">Minor Mobius 4D Classification &amp; Kikibouba Projection</strong>
                       <a href="{base_url}?tab=dimensions" class="ns-btn small secondary">Open Full 4D Observatory &rarr;</a>
                     </div>
                     <div class="ns-mobius-grid">
                       <div>{tesseract}</div>
                       <div>
                         <p style="margin:0 0 8px 0;font-size:13px;"><strong>4D Hyper-Classification:</strong> {hcls}</p>
                         <p style="margin:0 0 8px 0;font-size:12px;color:var(--ns-muted);"><strong>Kikibouba Read:</strong> {kiki}</p>
                         <p style="margin:0 0 8px 0;font-size:12px;color:var(--ns-muted);"><strong>Effective Dimensionality:</strong> {deff:.1}D &middot; <strong>Reality Index:</strong> {santa:.2}&times; as real as Santa</p>
                         <div style="text-align:center;">{radar}</div>
                       </div>
                     </div>
                   </div>

                   <div class="ns-box">
                     <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:8px;">
                       <strong style="font-size:12px;text-transform:uppercase;color:var(--ns-muted);">Top Standout World Census Scales</strong>
                       <a href="{base_url}?tab=census" style="font-size:12px;">All 86 Stats &rarr;</a>
                     </div>
                     <div style="display:flex;flex-wrap:wrap;gap:6px;">{top_badges}</div>
                   </div>

                   <div class="ns-box parchment">
                     <h2 class="ns-section-title" style="margin-top:0;">Recent Happenings</h2>
                     {happenings_html}
                   </div>"#,
                cr_ico = stat_icon("civil_rights"),
                cr_tier = civil_rights_tier(cr),
                cr_score = format_score(cr),
                cr_pct = (cr as f64 / 10.0).clamp(0.0, 100.0),
                ec_ico = stat_icon("economy"),
                ec_tier = economy_tier(ec),
                ec_score = format_score(ec),
                ec_pct = (ec as f64 / 10.0).clamp(0.0, 100.0),
                pf_ico = stat_icon("political_freedom"),
                pf_tier = political_freedom_tier(pf),
                pf_score = format_score(pf),
                pf_pct = (pf as f64 / 10.0).clamp(0.0, 100.0),
                prose_html = prose_html,
                pol_cnt = active_policies.len(),
                base_url = base_url,
                policy_pills = policy_pills,
                tesseract = render_mobius_tesseract_widget("mobius-ov-cv", &nation.name, mobius),
                hcls = esc(&mobius.hyper_classification),
                kiki = esc(&mobius.kikibouba_read),
                deff = mobius.effective_dimensions,
                santa = mobius.santa_reality_ratio,
                radar = render_radar_svg(mobius),
                top_badges = top_badges,
                happenings_html = happenings_html,
            )
        }
    };

    let body = format!(
        r#"<section class="ns-hero-banner">
             {banner_art}
             <div class="ns-hero-scrim">
               <div class="ns-hero-flag">{flag_svg}</div>
               <div>
                 <div class="ns-hero-pretitle">{pretitle}</div>
                 <h1 class="ns-hero-name">{name}</h1>
                 <div class="ns-hero-motto">"{motto}"</div>
                 <div class="ns-hero-meta">
                   <span class="ns-hero-pill"><strong>{cls}</strong></span>
                   <span class="ns-hero-pill">Region: <a href="/browse?region={reg_enc}">{reg}</a></span>
                   <span class="ns-hero-pill">Pop: <strong>{pop}</strong></span>
                   <span class="ns-hero-pill"><code>@{handle}</code></span>
                   {pds_pill}
                 </div>
               </div>
             </div>
           </section>

           <nav class="ns-tabs">
             {t_ov}
             {t_people}
             {t_gov}
             {t_econ}
             {t_sim}
             {t_pol}
             {t_dim}
             {t_cen}
             {t_pds}
           </nav>

           {owner_bar}
           {tab_body}"#,
        banner_art = render_banner_art(nation),
        flag_svg = render_flag_svg(&nation.flag, 156, 104),
        pretitle = esc(&nation.pretitle),
        name = esc(&nation.name),
        motto = esc(&nation.motto),
        cls = esc(&nation.classification),
        reg_enc = urlencoding::encode(&nation.region),
        reg = esc(&nation.region),
        pop = esc(&format_population(nation.population)),
        handle = esc(&nation.handle),
        pds_pill = pds_pill,
        t_ov = tab_link("overview", "Overview"),
        t_people = tab_link("people", "People"),
        t_gov = tab_link("government", "Government"),
        t_econ = tab_link("economy", "Economy"),
        t_sim = tab_link("simcluster", "Simcluster (36)"),
        t_pol = tab_link("policies", &format!("Policies ({})", active_policies.len())),
        t_dim = tab_link("dimensions", "4D Mobius"),
        t_cen = tab_link("census", "Rankings (86)"),
        t_pds = tab_link("pds", "PDS Record"),
        owner_bar = owner_bar,
        tab_body = tab_body,
    );

    layout(ctx, &body)
}

pub fn render_policies_compendium(
    ctx: &PageCtx<'_>,
    all_nations: &[NationRecord],
    cat_filter: &str,
) -> String {
    // Group policies into bidirectional pairs
    let mut pairs: BTreeMap<&str, (Option<&PolicyDef>, Option<&PolicyDef>)> = BTreeMap::new();
    for p in &ctx.data.policies {
        let entry = pairs.entry(p.pair_id.as_str()).or_insert((None, None));
        if p.side == "a" {
            entry.0 = Some(p);
        } else {
            entry.1 = Some(p);
        }
    }

    let count_with = |pid: &str| {
        all_nations
            .iter()
            .filter(|n| n.policies.iter().any(|x| x == pid))
            .count()
    };

    let cats = [
        ("", "All"),
        ("governance", "Governance"),
        ("economy", "Economy"),
        ("society", "Society"),
        ("health", "Health"),
        ("defense", "Defense"),
        ("environment", "Environment"),
        ("simcluster", "Simcluster"),
    ];
    let cat_pills: String = cats
        .iter()
        .map(|(k, label)| {
            let active = if *k == cat_filter {
                "background:var(--ns-green);color:#fff;border-color:var(--ns-green-dark);"
            } else {
                ""
            };
            let href = if k.is_empty() {
                "/policies".to_string()
            } else {
                format!("/policies?category={k}")
            };
            format!(
                r#"<a href="{href}" class="ns-badge {cls}" style="padding:4px 9px;text-decoration:none;{active}">{label}</a>"#,
                cls = if *k == "simcluster" { "sim" } else { "classic" }
            )
        })
        .collect::<Vec<_>>()
        .join(" ");

    let total_pairs = pairs.len();
    let mut shown_pairs = 0usize;
    let mut rows = String::new();
    for (pair_id, (a_opt, b_opt)) in pairs {
        let cat = a_opt.map(|p| p.category.as_str()).unwrap_or("governance");
        if !cat_filter.is_empty() && cat != cat_filter {
            continue;
        }
        shown_pairs += 1;
        let render_side = |p_opt: Option<&PolicyDef>| match p_opt {
            Some(p) => format!(
                r#"<div style="display:flex;gap:8px;align-items:flex-start;">
                     <div class="ns-policy-iconbox" style="width:28px;height:28px;">{ico}</div>
                     <div>
                       <strong>{name}</strong> <span class="ns-num" style="color:var(--ns-muted);">({cnt} nations)</span><br/>
                       <span style="font-size:11px;color:var(--ns-muted);">{desc}</span>
                     </div>
                   </div>"#,
                ico = policy_icon(&p.icon),
                name = esc(&p.name),
                cnt = count_with(&p.id),
                desc = esc(&p.description),
            ),
            None => String::new(),
        };
        rows.push_str(&format!(
            r#"<tr>
                 <td style="width:96px;"><span class="ns-badge {bcls}">{cat}</span><br/><span class="ns-num" style="font-size:10px;color:var(--ns-muted);">{pid}</span></td>
                 <td>{side_a}</td>
                 <td style="text-align:center;color:var(--ns-muted);font-weight:700;">&harr;</td>
                 <td>{side_b}</td>
               </tr>"#,
            bcls = if cat == "simcluster" { "sim" } else { "classic" },
            cat = esc(cat),
            pid = esc(pair_id),
            side_a = render_side(a_opt),
            side_b = render_side(b_opt),
        ));
    }

    let body = format!(
        r#"<h1 class="ns-title">National Policies Compendium ({total} Bidirectional Policies)</h1>
           <p class="ns-subtitle">{total_pairs} opposing policy pairs spanning classic NationStates governance, economy, law, society, health, defense, environment, and Simcluster/ATProto decrees. Enacting one direction automatically repeals its opposite pole and persists to your <code>net.simclusterstates.nation</code> PDS record.</p>
           <div class="ns-box" style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;padding:10px 12px;">
             <strong style="font-size:12px;margin-right:4px;">Category:</strong> {cat_pills}
             <span style="margin-left:auto;font-size:12px;color:var(--ns-muted);">Showing <strong>{shown_pairs}</strong> pairs ({shown_pol} policies)</span>
           </div>
           <table class="ns-table">
             <thead>
               <tr>
                 <th>Axis</th>
                 <th>Direction A</th>
                 <th></th>
                 <th>Direction B (Opposite Pole)</th>
               </tr>
             </thead>
             <tbody>{rows}</tbody>
           </table>"#,
        total = ctx.data.policies.len(),
        total_pairs = total_pairs,
        cat_pills = cat_pills,
        shown_pairs = shown_pairs,
        shown_pol = shown_pairs * 2,
        rows = rows,
    );
    layout(ctx, &body)
}

pub fn render_dimensions_lab(
    ctx: &PageCtx<'_>,
    featured_nation: &NationRecord,
    report: &MobiusReport,
    all_nations: &[NationRecord],
    manifold_points: &[ManifoldPoint],
) -> String {
    let mut table_rows = String::new();
    for n in all_nations {
        let r = crate::game::dimensions::analyze_nation_dimensions(n, all_nations, ctx.data);
        table_rows.push_str(&format!(
            r#"<tr>
                 <td style="width:48px;">{flag}</td>
                 <td><a href="/nation/{did}?tab=dimensions" style="font-weight:700;">{title}</a><br/><span style="font-size:11px;color:var(--ns-muted);">@{handle}</span></td>
                 <td><strong>{hcls}</strong></td>
                 <td class="ns-num">({x:+.2}, {y:+.2}, {z:+.2}, {w:+.2})</td>
                 <td class="ns-num">{deff:.1}D</td>
                 <td class="ns-num">{santa:.2}&times;</td>
               </tr>"#,
            flag = render_flag_svg(&n.flag, 40, 27),
            did = urlencoding::encode(&n.did),
            title = esc(&n.full_title()),
            handle = esc(&n.handle),
            hcls = esc(&r.hyper_classification),
            x = r.x_civil,
            y = r.y_economy,
            z = r.z_political,
            w = r.w_simcluster,
            deff = r.effective_dimensions,
            santa = r.santa_reality_ratio,
        ));
    }

    let body = format!(
        r#"<h1 class="ns-title">Minor Mobius's 4D Classification &amp; Dimensionality Lab</h1>
           <p class="ns-subtitle">Inspired by <code>@minormobius.bsky.social</code> (<code>four.mino.mobi</code> &middot; <code>kata.mino.mobi</code>): projecting every sovereign ATProto state from <strong>ℝ⁸⁶</strong> into a 4D hypercube, measuring Kikibouba geometry, and checking whether each nation is at least as real as Santa.</p>

           <div class="ns-mobius-grid">
             <div>{tesseract}</div>
             <div class="ns-box" style="text-align:center;">
               <div style="font-weight:700;font-size:12px;text-transform:uppercase;color:var(--ns-muted);margin-bottom:6px;">ℝ⁸⁶ &rarr; ℝ² World Simcluster Manifold</div>
               {manifold}
               <div class="ns-help">Click any nation to open its 4D Classification Observatory.</div>
             </div>
           </div>

           <h2 class="ns-section-title">All Indexed Nations in ℝ⁴ &amp; ℝ⁸⁶</h2>
           <table class="ns-table">
             <thead>
               <tr>
                 <th>Flag</th>
                 <th>Nation</th>
                 <th>4D Mobius Hyper-Classification</th>
                 <th>(X, Y, Z, W)</th>
                 <th>D_eff</th>
                 <th>Santa Line</th>
               </tr>
             </thead>
             <tbody>{table_rows}</tbody>
           </table>"#,
        tesseract = render_mobius_tesseract_widget("mobius-lab-cv", &featured_nation.name, report),
        manifold = render_world_manifold_svg(manifold_points),
        table_rows = table_rows,
    );
    layout(ctx, &body)
}

pub fn render_browse(
    ctx: &PageCtx<'_>,
    nations: &[NationRecord],
    query: &str,
    region_filter: &str,
    sort_stat: &str,
    regions: &[String],
) -> String {
    let mut region_opts = String::from(r#"<option value="">All Regions</option>"#);
    for r in regions {
        let sel = if r == region_filter { "selected" } else { "" };
        region_opts.push_str(&format!(r#"<option value="{v}" {sel}>{v}</option>"#, v = esc(r)));
    }

    let mut stat_opts = String::from(r#"<option value="">Recently Updated</option>"#);
    for s in &ctx.data.stats {
        let sel = if s.id == sort_stat { "selected" } else { "" };
        let prefix = if s.source == "simcluster" { "[Sim] " } else { "[NS] " };
        stat_opts.push_str(&format!(
            r#"<option value="{id}" {sel}>{prefix}{name}</option>"#,
            id = esc(&s.id),
            prefix = prefix,
            name = esc(&s.name)
        ));
    }

    let stat_col_label = if !sort_stat.is_empty() {
        let ico = stat_icon(sort_stat);
        let name = ctx
            .data
            .stat(sort_stat)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| sort_stat.to_string());
        format!("{ico}{}", esc(&name))
    } else {
        "Population".to_string()
    };

    let mut rows = String::new();
    for (idx, n) in nations.iter().enumerate() {
        let badge = if n.is_demo {
            r#"<span class="ns-badge demo">Sample</span>"#
        } else {
            r#"<span class="ns-badge">PDS</span>"#
        };
        let metric_cell = if !sort_stat.is_empty() {
            format!("<strong>{}</strong>", format_score(n.stat(sort_stat)))
        } else {
            esc(&format_population(n.population))
        };
        rows.push_str(&format!(
            r#"<tr>
                 <td class="ns-num">#{rank}</td>
                 <td style="width:54px;">{flag}</td>
                 <td>
                   <a href="/nation/{did_enc}" style="font-weight:700;">{title}</a> {badge}<br/>
                   <span style="font-size:12px;color:var(--ns-muted);">{cls} &middot; <em>"{motto}"</em></span>
                 </td>
                 <td><code>@{handle}</code></td>
                 <td>{region}</td>
                 <td class="ns-num">{metric_cell}</td>
               </tr>"#,
            rank = idx + 1,
            flag = render_flag_svg(&n.flag, 45, 30),
            did_enc = urlencoding::encode(&n.did),
            title = esc(&n.full_title()),
            badge = badge,
            cls = esc(&n.classification),
            motto = esc(&n.motto),
            handle = esc(&n.handle),
            region = esc(&n.region),
            metric_cell = metric_cell,
        ));
    }

    if rows.is_empty() {
        rows = r#"<tr><td colspan="6" style="text-align:center;color:var(--ns-muted);padding:18px;">No nations match your filter.</td></tr>"#.to_string();
    }

    let body = format!(
        r#"<h1 class="ns-title">Browse Nations</h1>
           <p class="ns-subtitle">Explore sovereign states across the simcluster, sort by any of the {stat_count} stats, or fetch any ATProto user's nation directly from their PDS.</p>

           <form method="get" action="/browse" class="ns-filter-bar">
             <div class="ns-field">
               <label for="q">Search Name / Handle / Motto</label>
               <input type="search" id="q" name="q" value="{q}" placeholder="e.g. eriskii, shoggoth, mobius..."/>
             </div>
             <div class="ns-field">
               <label for="region">Region</label>
               <select id="region" name="region">{region_opts}</select>
             </div>
             <div class="ns-field">
               <label for="stat">Sort by Stat</label>
               <select id="stat" name="stat">{stat_opts}</select>
             </div>
             <div><button type="submit" class="ns-btn">Filter</button></div>
           </form>

           <div class="ns-box parchment" style="padding:10px 14px;">
             <form method="post" action="/browse/sync" style="display:flex;gap:8px;flex-wrap:wrap;align-items:center;">
               <strong style="font-size:12px;">Sync from ATProto PDS:</strong>
               <input type="text" name="actor" placeholder="Enter handle or DID (e.g. eriskii.net, gracekind.net)" required style="flex:1 1 240px;padding:6px 8px;border:1px solid var(--ns-border-strong);"/>
               <button type="submit" class="ns-btn small secondary">Fetch <code>net.simclusterstates.nation</code></button>
             </form>
           </div>

           <table class="ns-table">
             <thead>
               <tr>
                 <th>Rank</th>
                 <th>Flag</th>
                 <th>Nation</th>
                 <th>Account</th>
                 <th>Region</th>
                 <th>{stat_col_label}</th>
               </tr>
             </thead>
             <tbody>{rows}</tbody>
           </table>"#,
        stat_count = ctx.data.stats.len(),
        q = esc(query),
        region_opts = region_opts,
        stat_opts = stat_opts,
        stat_col_label = stat_col_label,
        rows = rows,
    );

    layout(ctx, &body)
}

pub fn render_census(
    ctx: &PageCtx<'_>,
    stat: &StatDef,
    ranked_nations: &[NationRecord],
) -> String {
    let mut selector = String::new();
    for cat in category_order() {
        let items: Vec<&StatDef> = ctx.data.stats.iter().filter(|s| s.category == *cat).collect();
        if items.is_empty() {
            continue;
        }
        selector.push_str(&format!(r#"<optgroup label="{}">"#, esc(category_title(cat))));
        for s in items {
            let sel = if s.id == stat.id { "selected" } else { "" };
            selector.push_str(&format!(
                r#"<option value="{id}" {sel}>{name}</option>"#,
                id = esc(&s.id),
                name = esc(&s.name)
            ));
        }
        selector.push_str("</optgroup>");
    }

    let avg = if ranked_nations.is_empty() {
        500
    } else {
        ranked_nations.iter().map(|n| n.stat(&stat.id)).sum::<i64>() / ranked_nations.len() as i64
    };

    let fill_cls = if stat.source == "simcluster" {
        "ns-bar-fill sim"
    } else if stat.category == "economy" || stat.category == "industries" {
        "ns-bar-fill econ"
    } else {
        "ns-bar-fill"
    };

    let mut rows = String::new();
    for (idx, n) in ranked_nations.iter().enumerate() {
        let val = n.stat(&stat.id);
        let pct = (val as f64 / 10.0).clamp(0.0, 100.0);
        rows.push_str(&format!(
            r#"<tr>
                 <td class="ns-num"><strong>#{rank}</strong></td>
                 <td style="width:52px;">{flag}</td>
                 <td><a href="/nation/{did_enc}" style="font-weight:700;">{title}</a><br/><span style="font-size:11px;color:var(--ns-muted);">@{handle} &middot; {region}</span></td>
                 <td style="width:220px;"><div class="ns-bar-track"><div class="{fill_cls}" style="width:{pct:.1}%;"></div></div></td>
                 <td class="ns-num"><strong>{score}</strong></td>
               </tr>"#,
            rank = idx + 1,
            flag = render_flag_svg(&n.flag, 42, 28),
            did_enc = urlencoding::encode(&n.did),
            title = esc(&n.full_title()),
            handle = esc(&n.handle),
            region = esc(&n.region),
            fill_cls = fill_cls,
            pct = pct,
            score = format_score(val),
        ));
    }

    let source_badge = if let Some(cid) = stat.ns_census_id {
        format!(r#"<span class="ns-badge classic">Official NationStates Census #{cid}</span>"#)
    } else {
        r#"<span class="ns-badge sim">Simcluster Index</span>"#.to_string()
    };

    let mut all_scales_html = String::new();
    for cat in category_order() {
        let items: Vec<&StatDef> = ctx.data.stats.iter().filter(|s| s.category == *cat).collect();
        if items.is_empty() {
            continue;
        }
        let pills: String = items
            .iter()
            .map(|s| {
                let active_style = if s.id == stat.id {
                    "background:var(--ns-green);color:#fff;border-color:var(--ns-green-dark);"
                } else {
                    ""
                };
                format!(
                    r#"<a href="/census/{id}" class="ns-badge {cls}" style="text-decoration:none;padding:3px 7px;{active_style}">{ico}{name}</a>"#,
                    id = esc(&s.id),
                    cls = if s.source == "simcluster" { "sim" } else { "" },
                    active_style = active_style,
                    ico = stat_icon(&s.id),
                    name = esc(&s.name)
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        all_scales_html.push_str(&format!(
            r#"<div style="margin-bottom:10px;">
                 <div style="font-size:11px;font-weight:700;text-transform:uppercase;color:var(--ns-muted);margin-bottom:4px;">{cat_name} ({cnt})</div>
                 <div style="display:flex;flex-wrap:wrap;gap:5px;">{pills}</div>
               </div>"#,
            cat_name = esc(category_title(cat)),
            cnt = items.len(),
            pills = pills
        ));
    }

    let body = format!(
        r#"<h1 class="ns-title">{stat_ico}World Census: {name}</h1>
           <p class="ns-subtitle">{source_badge} &nbsp; {desc}</p>

           <div class="ns-filter-bar">
             <div class="ns-field">
               <label for="census-select">Switch World Census Scale ({total_stats} total)</label>
               <select id="census-select" onchange="window.location='/census/' + this.value">{selector}</select>
             </div>
             <div style="font-size:12px;color:var(--ns-muted);">
               Unit: <strong>{unit}</strong><br/>
               Range: <em>{low}</em> (0.0) &harr; <em>{high}</em> (100.0) &middot; World Avg: <strong>{avg}</strong>
             </div>
           </div>

           <table class="ns-table">
             <thead>
               <tr>
                 <th>Rank</th>
                 <th>Flag</th>
                 <th>Nation</th>
                 <th>Scale</th>
                 <th>Score</th>
               </tr>
             </thead>
             <tbody>{rows}</tbody>
           </table>

           <h2 class="ns-section-title">All {total_stats} World Census &amp; Simcluster Scales</h2>
           <div class="ns-box">{all_scales_html}</div>"#,
        stat_ico = stat_icon(&stat.id),
        name = esc(&stat.name),
        source_badge = source_badge,
        desc = esc(&stat.description),
        total_stats = ctx.data.stats.len(),
        selector = selector,
        unit = esc(&stat.unit),
        low = esc(&stat.low_label),
        high = esc(&stat.high_label),
        avg = format_score(avg),
        rows = rows,
        all_scales_html = all_scales_html,
    );

    layout(ctx, &body)
}

pub fn render_issues_inbox(
    ctx: &PageCtx<'_>,
    nation: &NationRecord,
    active: &[RenderedIssue],
    timer: &IssueTimerStatus,
    allow_instant_draw: bool,
) -> String {
    let mut cards = String::new();
    for iss in active {
        let origin_badge = if iss.origin == "classic_nationstates" {
            r#"<span class="ns-badge classic">Classic NS</span>"#
        } else {
            r#"<span class="ns-badge sim">Simcluster</span>"#
        };
        cards.push_str(&format!(
            r#"<div class="ns-box parchment">
                 <div class="ns-issue-kicker">Issue {id} &middot; {cat} &nbsp; {origin_badge}</div>
                 <h3 style="margin:4px 0 6px 0;font-family:var(--font-serif);"><a href="/issues/{id_enc}">{title}</a></h3>
                 <p style="margin:0 0 10px 0;font-size:13px;">{summary}</p>
                 <a href="/issues/{id_enc}" class="ns-btn small">Examine Debate ({opt_count} options) &rarr;</a>
               </div>"#,
            id = esc(&iss.id),
            id_enc = urlencoding::encode(&iss.id),
            cat = esc(&iss.category.replace('_', " ")),
            origin_badge = origin_badge,
            title = esc(&iss.title),
            summary = esc(&iss.summary),
            opt_count = iss.options.len(),
        ));
    }

    if cards.is_empty() {
        cards = r#"<div class="ns-box">Your desk is clear! A fresh Classic NationStates or Simcluster dilemma arrives automatically every 2 hours (check the live timer above, or browse all issues in the <a href="/codex">Codex</a>).</div>"#.to_string();
    }

    let dev_draw = if allow_instant_draw {
        r#"<form method="post" action="/issues/draw" style="margin:0;">
             <button type="submit" class="ns-btn small secondary">Dev: Draw Issue Now</button>
           </form>"#
    } else {
        ""
    };

    let secs_attr = timer.secs_until_next.unwrap_or(-1);
    let interval_mins = timer.interval_secs / 60;

    let body = format!(
        r#"<h1 class="ns-title">Issues Desk — {nation_name}</h1>
           <p class="ns-subtitle">Enacting policy decisions updates your 86 stats &amp; active policies and writes both <code>net.simclusterstates.decision</code> and updated <code>net.simclusterstates.nation</code> records to your ATProto PDS.</p>

           <div class="ns-box" style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:10px;background:#f2f6f0;">
             <div data-countdown="{secs_attr}">
               <strong>Issue Cadence:</strong> 1 new issue every <strong>{interval_mins} minutes</strong> (max {max_q} queued) &middot;
               Queue: <strong>{cur_q}/{max_q}</strong> &middot;
               Next arrival: <strong class="js-cd" style="font-family:var(--font-mono);color:var(--ns-green-dark);">{cd}</strong>
             </div>
             <div style="display:flex;gap:8px;align-items:center;">
               {dev_draw}
               <a href="/codex" class="ns-btn small secondary">Browse All {total_issues} Issues</a>
               <span style="font-size:12px;color:var(--ns-muted);">Answered: <strong>{answered}</strong></span>
             </div>
           </div>

           {cards}"#,
        nation_name = esc(&nation.full_title()),
        secs_attr = secs_attr,
        interval_mins = interval_mins,
        max_q = timer.max_queued,
        cur_q = timer.active_count,
        cd = esc(&timer.format_countdown()),
        dev_draw = dev_draw,
        total_issues = ctx.data.issues.len(),
        answered = nation.issues_answered,
        cards = cards,
    );

    layout(ctx, &body)
}

pub fn render_issue_detail(
    ctx: &PageCtx<'_>,
    nation: &NationRecord,
    issue: &RenderedIssue,
    can_decide: bool,
) -> String {
    let mut opts_html = String::new();
    for (idx, opt) in issue.options.iter().enumerate() {
        let policy_hint = opt
            .enacts_policy
            .as_deref()
            .and_then(|pid| ctx.data.policy(pid))
            .map(|p| {
                format!(
                    r#"<div style="margin-bottom:8px;"><span class="ns-badge {}">{}May Enact Policy: {}</span></div>"#,
                    if p.category == "simcluster" { "sim" } else { "classic" },
                    policy_icon(&p.icon),
                    esc(&p.name)
                )
            })
            .unwrap_or_default();

        let action_btn = if can_decide {
            format!(
                r#"<form method="post" action="/issues/{id}/resolve" style="margin:0;">
                     <input type="hidden" name="option_id" value="{opt_id}"/>
                     <button type="submit" class="ns-btn small">Accept Option {num}</button>
                   </form>"#,
                id = urlencoding::encode(&issue.id),
                opt_id = esc(&opt.id),
                num = idx + 1,
            )
        } else {
            r#"<span class="ns-help">Sign in and found a nation to enact this option on your PDS.</span>"#.to_string()
        };

        opts_html.push_str(&format!(
            r#"<div class="ns-option-card">
                 <div class="ns-option-advisor">{num}. {advisor}</div>
                 <p class="ns-option-quote">{quote}</p>
                 {policy_hint}
                 {action_btn}
               </div>"#,
            num = idx + 1,
            advisor = esc(&opt.advisor),
            quote = esc(&opt.quote),
            policy_hint = policy_hint,
            action_btn = action_btn,
        ));
    }

    let dismiss_block = if can_decide {
        format!(
            r#"<form method="post" action="/issues/{}/dismiss" style="margin-top:14px;">
                 <button type="submit" class="ns-btn secondary small">Dismiss Issue (Do Nothing)</button>
               </form>"#,
            urlencoding::encode(&issue.id)
        )
    } else {
        format!(
            r#"<div style="margin-top:14px;">
                 <a href="/codex/{id}?reroll=1" class="ns-btn secondary small">Re-roll Random Names</a>
                 <a href="/codex" class="ns-btn secondary small" style="margin-left:6px;">Back to Codex</a>
               </div>"#,
            id = urlencoding::encode(&issue.id)
        )
    };

    let origin_badge = if issue.origin == "classic_nationstates" {
        r#"<span class="ns-badge classic">Classic NationStates</span>"#
    } else {
        r#"<span class="ns-badge sim">Simcluster</span>"#
    };

    let tags_html = issue
        .tags
        .iter()
        .map(|t| format!(r#"<span class="ns-badge sim">{}</span>"#, esc(t)))
        .collect::<Vec<_>>()
        .join(" ");

    let body = format!(
        r#"<div class="ns-issue-header">
             <div class="ns-issue-kicker">The {nation_name} Daily &middot; Issue {id} &middot; {cat} &nbsp; {origin_badge}</div>
             <h1 class="ns-title">{title}</h1>
             <div style="margin-top:6px;">{tags_html}</div>
           </div>

           <div class="ns-box parchment">
             <h3 style="margin:0 0 6px 0;font-size:12px;text-transform:uppercase;letter-spacing:0.6px;color:var(--ns-muted);">The Issue</h3>
             <p style="margin:0;font-size:15px;line-height:1.6;">{summary}</p>
           </div>

           <h2 class="ns-section-title">The Debate</h2>
           {opts_html}
           {dismiss_block}"#,
        nation_name = esc(&nation.name),
        id = esc(&issue.id),
        cat = esc(&issue.category.replace('_', " ")),
        origin_badge = origin_badge,
        title = esc(&issue.title),
        tags_html = tags_html,
        summary = esc(&issue.summary),
        opts_html = opts_html,
        dismiss_block = dismiss_block,
    );

    layout(ctx, &body)
}

#[allow(clippy::too_many_arguments)]
pub fn render_issue_result(
    ctx: &PageCtx<'_>,
    nation: &NationRecord,
    issue_title: &str,
    advisor: &str,
    headline: &str,
    deltas: &BTreeMap<String, i64>,
    enacted_policy_id: Option<&str>,
    decision_uri: Option<&str>,
) -> String {
    let mut delta_pills = String::new();
    let mut sorted: Vec<(&String, &i64)> = deltas.iter().collect();
    sorted.sort_by(|a, b| b.1.abs().cmp(&a.1.abs()));
    for (stat_id, &delta) in sorted {
        let name = ctx
            .data
            .stat(stat_id)
            .map(|s| s.name.as_str())
            .unwrap_or(stat_id.as_str());
        let (cls, arrow, sign) = if delta >= 0 {
            ("pos", "&#9650;", "+")
        } else {
            ("neg", "&#9660;", "")
        };
        let mag = (delta.abs() as f64) / 10.0;
        let signed = if delta >= 0 {
            format!("{sign}{mag:.1}")
        } else {
            format!("-{mag:.1}")
        };
        delta_pills.push_str(&format!(
            r#"<span class="ns-delta {cls}">{ico}{arrow} {name} {signed}</span>"#,
            ico = stat_icon(stat_id)
        ));
    }

    let policy_banner = enacted_policy_id
        .and_then(|pid| ctx.data.policy(pid))
        .map(|p| {
            format!(
                r#"<div class="ns-box" style="margin-top:12px;">
                     <strong style="font-size:12px;text-transform:uppercase;color:var(--ns-muted);display:block;margin-bottom:6px;">New National Policy Enacted!</strong>
                     {}
                   </div>"#,
                render_policy_card(p, ctx.data)
            )
        })
        .unwrap_or_default();

    let pds_note = if let Some(u) = decision_uri {
        format!(
            r#"<p style="font-size:12px;color:var(--ns-muted);">Decision recorded on PDS: <a href="https://pdsls.dev/{u}" target="_blank"><code>{u}</code> &#8599;</a></p>"#,
            u = esc(u)
        )
    } else {
        String::new()
    };

    let body = format!(
        r#"<div class="ns-issue-header">
             <div class="ns-issue-kicker">Legislation Enacted &middot; {title}</div>
             <h1 class="ns-title">The Talking Point</h1>
           </div>

           <div class="ns-box parchment">
             <p style="font-size:16px;font-family:var(--font-serif);margin:0 0 8px 0;"><strong>{headline}.</strong></p>
             <p style="font-size:12px;color:var(--ns-muted);margin:0;">Proposed by {advisor}. {nation} is now classified as a <strong>{cls}</strong>.</p>
           </div>

           {policy_banner}

           <h2 class="ns-section-title">Recent Trends</h2>
           <div class="ns-delta-list">{delta_pills}</div>
           {pds_note}

           <div style="margin-top:20px;display:flex;gap:8px;flex-wrap:wrap;">
             <a href="/issues" class="ns-btn">Return to Issues Desk</a>
             <a href="/my-nation" class="ns-btn secondary">View Nation Profile</a>
           </div>"#,
        title = esc(issue_title),
        headline = esc(headline),
        advisor = esc(advisor),
        nation = esc(&nation.full_title()),
        cls = esc(&nation.classification),
        policy_banner = policy_banner,
        delta_pills = delta_pills,
        pds_note = pds_note,
    );

    layout(ctx, &body)
}

pub fn render_codex(
    ctx: &PageCtx<'_>,
    query: &str,
    category: &str,
    origin: &str,
    categories: &[String],
    filtered: &[&crate::game::issues::IssueDef],
) -> String {
    let mut cat_opts = String::from(r#"<option value="">All Categories</option>"#);
    for c in categories {
        let sel = if c == category { "selected" } else { "" };
        cat_opts.push_str(&format!(
            r#"<option value="{v}" {sel}>{label}</option>"#,
            v = esc(c),
            label = esc(&c.replace('_', " "))
        ));
    }

    let origin_opts = format!(
        r#"<option value="" {all}>All Origins ({tot})</option>
           <option value="classic_nationstates" {cl}>Classic NationStates ({cl_cnt})</option>
           <option value="simcluster" {sim}>Simcluster ({sim_cnt})</option>"#,
        all = if origin.is_empty() { "selected" } else { "" },
        tot = ctx.data.issues.len(),
        cl = if origin == "classic_nationstates" { "selected" } else { "" },
        cl_cnt = ctx.data.classic_issue_count(),
        sim = if origin == "simcluster" { "selected" } else { "" },
        sim_cnt = ctx.data.simcluster_issue_count(),
    );

    let mut rows = String::new();
    for iss in filtered {
        let ob = if iss.origin == "classic_nationstates" {
            r#"<span class="ns-badge classic">Classic NS</span>"#
        } else {
            r#"<span class="ns-badge sim">Simcluster</span>"#
        };
        let tags = iss
            .tags
            .iter()
            .take(3)
            .map(|t| format!(r#"<span class="ns-badge">{}</span>"#, esc(t)))
            .collect::<Vec<_>>()
            .join(" ");
        rows.push_str(&format!(
            r#"<tr>
                 <td class="ns-num"><code>{id}</code></td>
                 <td><a href="/codex/{id_enc}" style="font-weight:700;">{title}</a><br/><span style="font-size:11px;color:var(--ns-muted);">{cat}</span></td>
                 <td>{ob} {tags}</td>
                 <td class="ns-num">{opts} opts</td>
               </tr>"#,
            id = esc(&iss.id),
            id_enc = urlencoding::encode(&iss.id),
            title = esc(&iss.title),
            cat = esc(&iss.category.replace('_', " ")),
            ob = ob,
            tags = tags,
            opts = iss.options.len(),
        ));
    }

    let body = format!(
        r#"<h1 class="ns-title">Issue Codex ({total} Issues)</h1>
           <p class="ns-subtitle">{classic} Classic NationStates issues + {sim} Simcluster issues (including Minor Mobius 4D dimensionality &amp; <code>@basin.zone</code> cameos). Click any issue to preview live dynamic naming.</p>

           <form method="get" action="/codex" class="ns-filter-bar">
             <div class="ns-field">
               <label for="q">Search Title / Text / Tag</label>
               <input type="search" id="q" name="q" value="{q}" placeholder="e.g. mobius, basin, voting, nudity, claude, lean..."/>
             </div>
             <div class="ns-field">
               <label for="origin">Origin</label>
               <select id="origin" name="origin">{origin_opts}</select>
             </div>
             <div class="ns-field">
               <label for="category">Category</label>
               <select id="category" name="category">{cat_opts}</select>
             </div>
             <div><button type="submit" class="ns-btn">Filter</button></div>
           </form>

           <p style="font-size:12px;color:var(--ns-muted);">Showing <strong>{shown}</strong> of <strong>{total}</strong> issues.</p>

           <table class="ns-table">
             <thead>
               <tr>
                 <th>ID</th>
                 <th>Title</th>
                 <th>Origin &amp; Tags</th>
                 <th>Choices</th>
               </tr>
             </thead>
             <tbody>{rows}</tbody>
           </table>"#,
        total = ctx.data.issues.len(),
        classic = ctx.data.classic_issue_count(),
        sim = ctx.data.simcluster_issue_count(),
        q = esc(query),
        origin_opts = origin_opts,
        cat_opts = cat_opts,
        shown = filtered.len(),
        rows = rows,
    );

    layout(ctx, &body)
}

fn render_inline_md(raw: &str) -> String {
    let escaped = esc(raw);
    let mut out = String::with_capacity(escaped.len());
    let chars: Vec<char> = escaped.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '`' {
            if let Some(end) = chars[i + 1..].iter().position(|&c| c == '`') {
                out.push_str("<code>");
                for &c in &chars[i + 1..i + 1 + end] {
                    out.push(c);
                }
                out.push_str("</code>");
                i += end + 2;
                continue;
            }
        }
        if i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '*' {
            if let Some(end) = chars[i + 2..]
                .windows(2)
                .position(|w| w[0] == '*' && w[1] == '*')
            {
                out.push_str("<strong>");
                for &c in &chars[i + 2..i + 2 + end] {
                    out.push(c);
                }
                out.push_str("</strong>");
                i += end + 4;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub fn render_cultural_report(ctx: &PageCtx<'_>, markdown: &str) -> String {
    let mut html = String::new();
    let mut in_ul = false;
    let mut in_table = false;
    let mut table_header_done = false;

    for line in markdown.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') && in_table {
            html.push_str("</tbody></table>");
            in_table = false;
            table_header_done = false;
        }
        if !(trimmed.starts_with("- ") || trimmed.starts_with("* ")) && in_ul {
            html.push_str("</ul>");
            in_ul = false;
        }

        if trimmed.is_empty() {
            continue;
        } else if trimmed == "---" {
            html.push_str("<hr style=\"border:0;border-top:1px solid var(--ns-border);margin:18px 0;\"/>");
        } else if let Some(rest) = trimmed.strip_prefix("# ") {
            html.push_str(&format!("<h1 class=\"ns-title\">{}</h1>", render_inline_md(rest)));
        } else if let Some(rest) = trimmed.strip_prefix("## ") {
            html.push_str(&format!("<h2 class=\"ns-section-title\">{}</h2>", render_inline_md(rest)));
        } else if let Some(rest) = trimmed.strip_prefix("### ") {
            html.push_str(&format!("<h3 style=\"font-family:var(--font-serif);color:var(--ns-green-dark);margin:16px 0 6px 0;\">{}</h3>", render_inline_md(rest)));
        } else if let Some(rest) = trimmed.strip_prefix("#### ") {
            html.push_str(&format!("<h4 style=\"margin:14px 0 4px 0;color:var(--ns-text);\">{}</h4>", render_inline_md(rest)));
        } else if let Some(rest) = trimmed.strip_prefix("> ") {
            html.push_str(&format!("<div class=\"ns-box parchment\" style=\"margin:8px 0;padding:8px 12px;\">{}</div>", render_inline_md(rest)));
        } else if trimmed.starts_with('|') && trimmed.ends_with('|') {
            let cells: Vec<&str> = trimmed
                .trim_matches('|')
                .split('|')
                .map(|c| c.trim())
                .collect();
            let is_sep = cells
                .iter()
                .all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':' || ch == ' '));
            if is_sep {
                continue;
            }
            if !in_table {
                html.push_str("<table class=\"ns-table\" style=\"margin:12px 0;\"><thead><tr>");
                for c in &cells {
                    html.push_str(&format!("<th>{}</th>", render_inline_md(c)));
                }
                html.push_str("</tr></thead><tbody>");
                in_table = true;
                table_header_done = true;
            } else if table_header_done {
                html.push_str("<tr>");
                for c in &cells {
                    html.push_str(&format!("<td>{}</td>", render_inline_md(c)));
                }
                html.push_str("</tr>");
            }
        } else if let Some(rest) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            if !in_ul {
                html.push_str("<ul style=\"margin:6px 0 12px 20px;padding:0;\">");
                in_ul = true;
            }
            html.push_str(&format!("<li style=\"margin-bottom:4px;\">{}</li>", render_inline_md(rest)));
        } else {
            html.push_str(&format!("<p style=\"margin:0 0 10px 0;\">{}</p>", render_inline_md(trimmed)));
        }
    }
    if in_ul {
        html.push_str("</ul>");
    }
    if in_table {
        html.push_str("</tbody></table>");
    }

    layout(ctx, &html)
}
