use std::collections::{BTreeMap, HashMap};

use crate::config::Config;
use crate::db::{DecisionRow, NationRecord, Session};
use crate::game::GameData;
use crate::game::classification::generate_nation_prose;
use crate::game::flags::{FLAG_EMBLEMS, FLAG_PATTERNS, render_flag_svg};
use crate::game::issues::RenderedIssue;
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

pub struct PageCtx<'a> {
    pub title: &'a str,
    pub active_nav: &'a str,
    pub session: Option<&'a Session>,
    pub has_nation: bool,
    pub data: &'a GameData,
    pub total_nations: usize,
    pub notice: Option<&'a str>,
    pub error: Option<&'a str>,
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

    let nation_links = if ctx.session.is_some() {
        if ctx.has_nation {
            format!(
                r#"<li><a href="/my-nation" class="{}">My Nation</a></li>
                   <li><a href="/issues" class="{}">Issues Desk</a></li>
                   <li><a href="/found" class="{}">Edit / Re-Found</a></li>"#,
                nav_cls("my_nation"),
                nav_cls("issues"),
                nav_cls("found"),
            )
        } else {
            format!(
                r#"<li><a href="/found" class="{}">Found Your Nation</a></li>"#,
                nav_cls("found")
            )
        }
    } else {
        format!(
            r#"<li><a href="/login" class="{}">PDS OAuth Login</a></li>"#,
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

    format!(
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
          <li><a href="/" class="{nav_home}">Overview</a></li>
          {nation_links}
        </ul>
      </div>
      <div class="ns-nav-section">
        <h4>The World</h4>
        <ul class="ns-nav-list">
          <li><a href="/browse" class="{nav_browse}">Browse Nations</a></li>
          <li><a href="/census" class="{nav_census}">World Census</a></li>
          <li><a href="/codex" class="{nav_codex}">Issue Codex ({issue_count})</a></li>
          <li><a href="/report" class="{nav_report}">Cultural Report</a></li>
        </ul>
      </div>
      <div class="ns-nav-section">
        <h4>ATProto</h4>
        <ul class="ns-nav-list">
          <li><a href="/oauth/client-metadata.json" target="_blank">OAuth Metadata</a></li>
          <li><a href="/api/nations" target="_blank">Nations JSON API</a></li>
          <li><a href="/api/stats" target="_blank">Stats Schema ({stat_count})</a></li>
        </ul>
      </div>
      <div class="ns-sidebar-meta">
        <strong>{total_nations}</strong> indexed nations<br/>
        <strong>{official_stats}</strong> NationStates stats<br/>
        <strong>{sim_stats}</strong> Simcluster stats<br/>
        <strong>{issue_count}</strong> cultural issues<br/>
        Lexicon: <code>net.simclusterstates.nation</code>
      </div>
    </aside>

    <main class="ns-main">
      {alert_html}
      {body}
      <footer class="ns-footer">
        sim(cluster)states — sovereign nations stored as ATProto records on your Personal Data Server.
      </footer>
    </main>
  </div>
</body>
</html>"#,
        title = esc(ctx.title),
        topbar_right = topbar_right,
        nav_home = nav_cls("home"),
        nation_links = nation_links,
        nav_browse = nav_cls("browse"),
        nav_census = nav_cls("census"),
        nav_codex = nav_cls("codex"),
        nav_report = nav_cls("report"),
        issue_count = ctx.data.issues.len(),
        stat_count = ctx.data.stats.len(),
        total_nations = ctx.total_nations,
        official_stats = ctx.data.official_stat_count(),
        sim_stats = ctx.data.simcluster_stat_count(),
        alert_html = alert_html,
        body = body,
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
                 <p style="margin:0 0 10px 0;"><strong>{}</strong> ({}) — Population {}. Record anchored at <code>{}</code>.</p>
                 <a href="/my-nation" class="ns-btn">View Your Nation</a>
                 <a href="/issues" class="ns-btn secondary" style="margin-left:8px;">Open Issues Desk</a>
               </div>"#,
            esc(&nation.leader),
            esc(&nation.full_title()),
            esc(&nation.classification),
            esc(&format_population(nation.population)),
            esc(&nation.at_uri),
        )
    } else if let Some(sess) = ctx.session {
        format!(
            r#"<div class="ns-box parchment">
                 <h2 style="margin:0 0 6px 0;font-family:var(--font-serif);color:var(--ns-green-dark);">Signed in as @{}</h2>
                 <p style="margin:0 0 10px 0;">You do not have a <code>net.simclusterstates.nation</code> record on <code>{}</code> yet. Found your nation now and anchor it directly to your PDS.</p>
                 <a href="/found" class="ns-btn">Found Your Nation</a>
               </div>"#,
            esc(&sess.handle),
            esc(&sess.pds_url),
        )
    } else {
        r#"<div class="ns-box parchment">
             <h2 style="margin:0 0 6px 0;font-family:var(--font-serif);color:var(--ns-green-dark);">Sign in with ATProto PDS OAuth</h2>
             <p style="margin:0 0 10px 0;">Found a nation on your own Personal Data Server (Bluesky or self-hosted PDS). Your nation state and policy decisions are published as real <code>net.simclusterstates.nation</code> records on your account.</p>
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
                   <span style="font-size:12px;color:var(--ns-muted);">{} · <em>"{}"</em></span>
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
           <p class="ns-subtitle">A minimal, ATProto-native nation simulation inspired by NationStates and the Bluesky simcluster.</p>

           <div class="ns-kpi-row">
             <div class="ns-kpi"><div class="ns-kpi-val">{nations}</div><div class="ns-kpi-lbl">Indexed Nations</div></div>
             <div class="ns-kpi"><div class="ns-kpi-val">{stats}</div><div class="ns-kpi-lbl">Census &amp; Simcluster Stats</div></div>
             <div class="ns-kpi"><div class="ns-kpi-val">{issues}</div><div class="ns-kpi-lbl">Satirical Issues</div></div>
             <div class="ns-kpi"><div class="ns-kpi-val">ATProto</div><div class="ns-kpi-lbl">PDS OAuth + Records</div></div>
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
           <p style="margin-top:10px;">
             <a href="/browse" class="ns-btn secondary small">Browse &amp; Filter All Nations</a>
             <a href="/census" class="ns-btn secondary small" style="margin-left:6px;">Explore World Census</a>
             <a href="/codex" class="ns-btn secondary small" style="margin-left:6px;">Preview {issues} Issues</a>
           </p>"#,
        nations = ctx.total_nations,
        stats = ctx.data.stats.len(),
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
            "Running in <strong>Public Web OAuth mode</strong> with client metadata at <code>{}</code>.",
            esc(&config.client_id())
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
                   <input type="text" id="name" name="name" maxlength="64" required value="{default_name}" placeholder="e.g. Latentia, Norvidstan, Tormentia"/>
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
                 <div class="ns-flag-card">
                   <div id="flag-preview">{flag_preview}</div>
                   <div class="ns-help">Saved as compact JSON in your PDS record</div>
                 </div>
               </div>
             </div>

             <div class="ns-box">
               <h2 class="ns-section-title" style="margin-top:0;">3. Founding Ideology Questionnaire</h2>
               <p style="margin-top:0;font-size:13px;color:var(--ns-muted);">Your answers calibrate your starting Civil Rights, Economy, Political Freedom, Government Classification, and all {stat_count} Census &amp; Simcluster indices.</p>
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

pub fn render_nation_profile(
    ctx: &PageCtx<'_>,
    nation: &NationRecord,
    ranks: &HashMap<String, usize>,
    total_nations: usize,
    decisions: &[DecisionRow],
    is_owner: bool,
) -> String {
    let prose_html: String = generate_nation_prose(nation, ctx.data)
        .into_iter()
        .map(|p| format!("<p>{}</p>", esc(&p)))
        .collect();

    let cr = nation.stat("civil_rights");
    let ec = nation.stat("economy");
    let pf = nation.stat("political_freedom");

    let pds_badge = if nation.is_demo {
        r#"<span class="ns-badge demo">Sample Nation</span>"#.to_string()
    } else if let Some(url) = nation.pdsls_url() {
        format!(
            r#"<a href="{}" target="_blank" class="ns-badge" title="Inspect live ATProto record on pdsls.dev">Verified PDS Record &#8599;</a>"#,
            esc(&url)
        )
    } else {
        r#"<span class="ns-badge">ATProto Record</span>"#.to_string()
    };

    let owner_actions = if is_owner {
        r#"<div style="margin:10px 0 14px 0;display:flex;gap:8px;flex-wrap:wrap;">
             <a href="/issues" class="ns-btn small">Open Issues Desk</a>
             <a href="/found" class="ns-btn small secondary">Edit Nation</a>
             <form method="post" action="/my-nation/sync" style="margin:0;">
               <button type="submit" class="ns-btn small secondary">Re-Publish to PDS</button>
             </form>
           </div>"#
    } else {
        ""
    };

    // Group stats by category
    let mut stats_sections = String::new();
    for cat in category_order() {
        let cat_stats: Vec<&StatDef> = ctx
            .data
            .stats
            .iter()
            .filter(|s| s.category == *cat)
            .collect();
        if cat_stats.is_empty() {
            continue;
        }
        let is_sim = *cat == "simcluster";
        let mut items = String::new();
        for s in &cat_stats {
            let val = nation.stat(&s.id);
            let pct = (val as f64 / 10.0).clamp(0.0, 100.0);
            let rank = ranks.get(&s.id).copied().unwrap_or(1);
            let fill_cls = if is_sim { "ns-bar-fill sim" } else { "ns-bar-fill" };
            let src_tag = if let Some(cid) = s.ns_census_id {
                format!(r#"<span class="ns-num" style="color:var(--ns-muted);">NS #{cid}</span>"#)
            } else {
                r#"<span class="ns-badge sim">Simcluster</span>"#.to_string()
            };
            items.push_str(&format!(
                r#"<div class="ns-stat-row">
                     <div class="ns-stat-top">
                       <a href="/census/{id}" style="font-weight:600;">{name}</a>
                       <span>{src_tag} &nbsp; <strong class="ns-num">{score}</strong> <span class="ns-num" style="color:var(--ns-muted);">(#{rank}/{total})</span></span>
                     </div>
                     <div class="ns-stat-desc">{desc} <em>({low} &harr; {high})</em></div>
                     <div class="ns-bar-track"><div class="{fill_cls}" style="width:{pct:.1}%;"></div></div>
                   </div>"#,
                id = esc(&s.id),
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
        stats_sections.push_str(&format!(
            r#"<h2 class="ns-section-title">{title} ({count})</h2>
               <div class="ns-stats-grid">{items}</div>"#,
            title = esc(category_title(cat)),
            count = cat_stats.len(),
            items = items,
        ));
    }

    let happenings_html = if !decisions.is_empty() {
        let mut lis = String::new();
        for d in decisions.iter().take(12) {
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
        r#"<p style="font-size:13px;color:var(--ns-muted);margin:0;">No legislation enacted yet. Visit the Issues Desk to shape national destiny.</p>"#.to_string()
    };

    let pretty_record =
        serde_json::to_string_pretty(&nation.to_atproto_payload()).unwrap_or_default();

    let body = format!(
        r#"<div class="ns-nation-header">
             <div>
               <h1 class="ns-title">{full_title}</h1>
               <p class="ns-subtitle"><strong>{classification}</strong> &middot; Region: <a href="/browse?region={region_enc}">{region}</a></p>
               <div class="ns-meta-strip">
                 <span>Account: <code>@{handle}</code></span>
                 <span>Population: <strong>{pop}</strong></span>
                 <span>Issues Answered: <strong>{answered}</strong></span>
                 <span>Currency: <strong>{currency}</strong></span>
                 <span>Animal: <strong>{animal}</strong></span>
                 <span>{pds_badge}</span>
               </div>
               {owner_actions}
               <div class="ns-prose">{prose_html}</div>
             </div>
             <div class="ns-flag-card">
               {flag_svg}
               <p class="ns-motto">"{motto}"</p>
               <div style="margin-top:8px;font-size:11px;color:var(--ns-muted);word-break:break-all;">
                 <div>Capital: <strong>{capital}</strong></div>
                 <div>Leader: <strong>{leader}</strong></div>
                 <div>Faith: <strong>{religion}</strong></div>
               </div>
             </div>
           </div>

           <div class="ns-bigthree">
             <div class="ns-meter">
               <div class="ns-meter-label">Civil Rights</div>
               <div class="ns-meter-tier">{cr_tier} <span class="ns-num">({cr_score})</span></div>
               <div class="ns-bar-track"><div class="ns-bar-fill" style="width:{cr_pct:.1}%;"></div></div>
             </div>
             <div class="ns-meter">
               <div class="ns-meter-label">Economy</div>
               <div class="ns-meter-tier">{ec_tier} <span class="ns-num">({ec_score})</span></div>
               <div class="ns-bar-track"><div class="ns-bar-fill" style="width:{ec_pct:.1}%;"></div></div>
             </div>
             <div class="ns-meter">
               <div class="ns-meter-label">Political Freedom</div>
               <div class="ns-meter-tier">{pf_tier} <span class="ns-num">({pf_score})</span></div>
               <div class="ns-bar-track"><div class="ns-bar-fill" style="width:{pf_pct:.1}%;"></div></div>
             </div>
           </div>

           <div class="ns-box parchment">
             <h2 class="ns-section-title" style="margin-top:0;">Recent Happenings</h2>
             {happenings_html}
           </div>

           {stats_sections}

           <details class="ns-box" style="margin-top:20px;">
             <summary style="cursor:pointer;font-weight:700;color:var(--ns-green-dark);">ATProto Record Inspector (<code>{at_uri}</code>)</summary>
             <p style="font-size:12px;color:var(--ns-muted);">
               PDS: <code>{pds_url}</code> · DID: <code>{did}</code> · CID: <code>{cid}</code>
             </p>
             <pre class="ns-json">{pretty_record}</pre>
           </details>"#,
        full_title = esc(&nation.full_title()),
        classification = esc(&nation.classification),
        region_enc = urlencoding::encode(&nation.region),
        region = esc(&nation.region),
        handle = esc(&nation.handle),
        pop = esc(&format_population(nation.population)),
        answered = nation.issues_answered,
        currency = esc(&nation.currency),
        animal = esc(&nation.animal),
        pds_badge = pds_badge,
        owner_actions = owner_actions,
        prose_html = prose_html,
        flag_svg = render_flag_svg(&nation.flag, 210, 140),
        motto = esc(&nation.motto),
        capital = esc(&nation.capital),
        leader = esc(&nation.leader),
        religion = esc(&nation.religion),
        cr_tier = civil_rights_tier(cr),
        cr_score = format_score(cr),
        cr_pct = (cr as f64 / 10.0).clamp(0.0, 100.0),
        ec_tier = economy_tier(ec),
        ec_score = format_score(ec),
        ec_pct = (ec as f64 / 10.0).clamp(0.0, 100.0),
        pf_tier = political_freedom_tier(pf),
        pf_score = format_score(pf),
        pf_pct = (pf as f64 / 10.0).clamp(0.0, 100.0),
        happenings_html = happenings_html,
        stats_sections = stats_sections,
        at_uri = esc(&nation.at_uri),
        pds_url = esc(&nation.pds_url),
        did = esc(&nation.did),
        cid = esc(nation.cid.as_deref().unwrap_or("local")),
        pretty_record = esc(&pretty_record),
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
        ctx.data
            .stat(sort_stat)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| sort_stat.to_string())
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
           <p class="ns-subtitle">Explore sovereign states across the simcluster, filter by region, sort by any of the {stat_count} stats, or fetch any player's nation straight from their ATProto PDS.</p>

           <form method="get" action="/browse" class="ns-filter-bar">
             <div class="ns-field">
               <label for="q">Search Name / Handle / Motto</label>
               <input type="search" id="q" name="q" value="{q}" placeholder="e.g. eriskii, shoggoth, republic..."/>
             </div>
             <div class="ns-field">
               <label for="region">Region</label>
               <select id="region" name="region">{region_opts}</select>
             </div>
             <div class="ns-field">
               <label for="stat">Sort by Stat</label>
               <select id="stat" name="stat">{stat_opts}</select>
             </div>
             <div>
               <button type="submit" class="ns-btn">Filter</button>
             </div>
           </form>

           <div class="ns-box parchment" style="padding:10px 14px;">
             <form method="post" action="/browse/sync" style="display:flex;gap:8px;flex-wrap:wrap;align-items:center;">
               <strong style="font-size:12px;">Sync from ATProto PDS:</strong>
               <input type="text" name="actor" placeholder="Enter handle or DID (e.g. gracekind.net, eriskii.net)" required style="flex:1 1 240px;padding:6px 8px;border:1px solid var(--ns-border-strong);"/>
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
        stat_col_label = esc(&stat_col_label),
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
        format!(r#"<span class="ns-badge">Official NationStates Census #{cid}</span>"#)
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
                    r#"<a href="/census/{id}" class="ns-badge {cls}" style="text-decoration:none;padding:3px 7px;{active_style}">{name}</a>"#,
                    id = esc(&s.id),
                    cls = if s.source == "simcluster" { "sim" } else { "" },
                    active_style = active_style,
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
        r#"<h1 class="ns-title">World Census: {name}</h1>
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
) -> String {
    let mut cards = String::new();
    for iss in active {
        cards.push_str(&format!(
            r#"<div class="ns-box parchment">
                 <div class="ns-issue-kicker">Issue {id} &middot; {cat}</div>
                 <h3 style="margin:3px 0 6px 0;font-family:var(--font-serif);"><a href="/issues/{id_enc}">{title}</a></h3>
                 <p style="margin:0 0 10px 0;font-size:13px;">{summary}</p>
                 <a href="/issues/{id_enc}" class="ns-btn small">Examine Debate ({opt_count} options) &rarr;</a>
               </div>"#,
            id = esc(&iss.id),
            id_enc = urlencoding::encode(&iss.id),
            cat = esc(&iss.category.replace('_', " ")),
            title = esc(&iss.title),
            summary = esc(&iss.summary),
            opt_count = iss.options.len(),
        ));
    }

    if cards.is_empty() {
        cards = r#"<div class="ns-box">Your desk is clear! Click <strong>Draw New Issue</strong> to pull a fresh dilemma from the simcluster wire.</div>"#.to_string();
    }

    let body = format!(
        r#"<h1 class="ns-title">Issues Desk — {nation_name}</h1>
           <p class="ns-subtitle">Enacting policy decisions updates your nation's 86 stats and writes both <code>net.simclusterstates.decision</code> and updated <code>net.simclusterstates.nation</code> records to your PDS.</p>

           <div style="margin-bottom:14px;display:flex;gap:8px;flex-wrap:wrap;align-items:center;">
             <form method="post" action="/issues/draw" style="margin:0;">
               <button type="submit" class="ns-btn">Draw New Issue</button>
             </form>
             <a href="/codex" class="ns-btn secondary">Browse All {total_issues} Issues</a>
             <span style="font-size:12px;color:var(--ns-muted);">Answered so far: <strong>{answered}</strong></span>
           </div>

           {cards}"#,
        nation_name = esc(&nation.full_title()),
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
                 {action_btn}
               </div>"#,
            num = idx + 1,
            advisor = esc(&opt.advisor),
            quote = esc(&opt.quote),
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

    let tags_html = issue
        .tags
        .iter()
        .map(|t| format!(r#"<span class="ns-badge sim">{}</span>"#, esc(t)))
        .collect::<Vec<_>>()
        .join(" ");

    let body = format!(
        r#"<div class="ns-issue-header">
             <div class="ns-issue-kicker">The {nation_name} Daily &middot; Issue {id} &middot; {cat}</div>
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
        title = esc(&issue.title),
        summary = esc(&issue.summary),
        opts_html = opts_html,
        dismiss_block = dismiss_block,
    );

    layout(ctx, &body)
}

pub fn render_issue_result(
    ctx: &PageCtx<'_>,
    nation: &NationRecord,
    issue_title: &str,
    advisor: &str,
    headline: &str,
    deltas: &BTreeMap<String, i64>,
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
            r#"<span class="ns-delta {cls}">{arrow} {name} {signed}</span>"#
        ));
    }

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
        delta_pills = delta_pills,
        pds_note = pds_note,
    );

    layout(ctx, &body)
}

pub fn render_codex(
    ctx: &PageCtx<'_>,
    query: &str,
    category: &str,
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

    let mut rows = String::new();
    for iss in filtered {
        let tags = iss
            .tags
            .iter()
            .take(4)
            .map(|t| format!(r#"<span class="ns-badge sim">{}</span>"#, esc(t)))
            .collect::<Vec<_>>()
            .join(" ");
        rows.push_str(&format!(
            r#"<tr>
                 <td class="ns-num"><code>{id}</code></td>
                 <td><a href="/codex/{id_enc}" style="font-weight:700;">{title}</a><br/><span style="font-size:11px;color:var(--ns-muted);">{cat}</span></td>
                 <td>{tags}</td>
                 <td class="ns-num">{opts} opts</td>
               </tr>"#,
            id = esc(&iss.id),
            id_enc = urlencoding::encode(&iss.id),
            title = esc(&iss.title),
            cat = esc(&iss.category.replace('_', " ")),
            tags = tags,
            opts = iss.options.len(),
        ));
    }

    let body = format!(
        r#"<h1 class="ns-title">Simcluster Issue Codex ({total} Issues)</h1>
           <p class="ns-subtitle">Every issue uses dynamic NationStates + Simcluster naming macros (<code>@@NAME@@</code>, <code>@@RANDOMNAME1@@</code>, <code>@@SIMHANDLE1@@</code>, <code>@@MODELNAME@@</code>, etc.). Click any issue to preview live rendering.</p>

           <form method="get" action="/codex" class="ns-filter-bar">
             <div class="ns-field">
               <label for="q">Search Title / Text / Tag</label>
               <input type="search" id="q" name="q" value="{q}" placeholder="e.g. norvid, claude, pds, vaguepost, lean..."/>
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
                 <th>Tags</th>
                 <th>Choices</th>
               </tr>
             </thead>
             <tbody>{rows}</tbody>
           </table>"#,
        total = ctx.data.issues.len(),
        q = esc(query),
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
