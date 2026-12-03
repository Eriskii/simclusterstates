use serde::Serialize;

use crate::db::NationRecord;
use crate::game::GameData;

/// Minor Mobius's Hyperdimensional Classification & Silly Projection Engine.
/// Extends classic NationStates' 3D classification cube (Civil Rights x Economy x Political Freedom)
/// into ℝ⁴ (adding Axis W: Simcluster Hyper-Acceleration) and full ℝ⁸⁶ distance geometry!

#[derive(Debug, Clone, Serialize)]
pub struct MobiusReport {
    /// 4D hypercube coordinates in [-1.0, 1.0]^4
    pub x_civil: f64,
    pub y_economy: f64,
    pub z_political: f64,
    pub w_simcluster: f64,
    /// 4D Hyper-Classification title (classic NS + Minor Mobius W-axis extension)
    pub hyper_classification: String,
    /// Kikibouba geometry reading ("Contained Corner" vs "Thrusting Into the Unknown")
    pub kikibouba_read: String,
    /// Effective dimensionality D_eff across all 86 stats
    pub effective_dimensions: f64,
    /// "At least as real as Santa" epistemic calibration ratio
    pub santa_reality_ratio: f64,
    /// 6-axis radar scores (0..=100)
    pub radar_axes: Vec<(&'static str, f64)>,
    /// Nearest & farthest nations in ℝ⁸⁶
    pub nearest_neighbor: Option<(String, String, f64)>,
    pub antipodal_nemesis: Option<(String, String, f64)>,
}

#[derive(Debug, Clone)]
pub struct ManifoldPoint {
    pub did: String,
    pub name: String,
    pub handle: String,
    pub x: f64, // -1.0 .. 1.0  (Order/Rigor <-> Chaos/Vibes)
    pub y: f64, // -1.0 .. 1.0  (Classic NS <-> Hyper-Simcluster)
    pub is_target: bool,
}

fn norm(val: i64) -> f64 {
    ((val.clamp(0, 1000) as f64) - 500.0) / 500.0
}

fn avg_stats(nation: &NationRecord, ids: &[&str]) -> f64 {
    if ids.is_empty() {
        return 50.0;
    }
    let sum: f64 = ids.iter().map(|id| nation.stat(id) as f64 / 10.0).sum();
    sum / ids.len() as f64
}

pub fn simcluster_w_axis(nation: &NationRecord, data: &GameData) -> f64 {
    let sim_vals: Vec<f64> = data
        .stats
        .iter()
        .filter(|s| s.source == "simcluster")
        .map(|s| nation.stat(&s.id) as f64)
        .collect();
    if sim_vals.is_empty() {
        return 0.0;
    }
    let mean = sim_vals.iter().sum::<f64>() / sim_vals.len() as f64;
    ((mean - 500.0) / 300.0).clamp(-1.0, 1.0)
}

pub fn distance_86d(a: &NationRecord, b: &NationRecord, data: &GameData) -> f64 {
    let sq: f64 = data
        .stats
        .iter()
        .map(|s| {
            let da = (a.stat(&s.id) - b.stat(&s.id)) as f64 / 10.0;
            da * da
        })
        .sum();
    sq.sqrt()
}

pub fn analyze_nation_dimensions(
    nation: &NationRecord,
    all_nations: &[NationRecord],
    data: &GameData,
) -> MobiusReport {
    let x = norm(nation.stat("civil_rights"));
    let y = norm(nation.stat("economy"));
    let z = norm(nation.stat("political_freedom"));
    let w = simcluster_w_axis(nation, data);

    let w_prefix = if w >= 0.45 {
        "4D Hyperpipe"
    } else if w >= 0.15 {
        "Tesseract-Folded"
    } else if w <= -0.35 {
        "Strictly Euclidean"
    } else {
        "Ribbon-Projected"
    };

    let hyper_classification = format!("{w_prefix} {}", nation.classification);

    let radius_4d = (x * x + y * y + z * z + w * w).sqrt();
    let kikibouba_read = if radius_4d >= 1.15 {
        "Kiki-Expansive — thrusting aggressively out of the 4-cube into unknown latent corners"
            .to_string()
    } else if radius_4d >= 0.65 {
        "Asymmetric Ribbon — spanning the hyperpipe in two dimensions without occluding flow"
            .to_string()
    } else {
        "Bouba-Contained — comfortably filling out the cozy central Voronoi cell"
            .to_string()
    };

    // Effective dimensionality via participation ratio of squared deviations from 50.0 across 86 stats
    let devs: Vec<f64> = data
        .stats
        .iter()
        .map(|s| ((nation.stat(&s.id) - 500) as f64 / 10.0).powi(2) + 4.0)
        .collect();
    let sum1: f64 = devs.iter().sum();
    let sum2: f64 = devs.iter().map(|d| d * d).sum();
    let effective_dimensions = if sum2 > 0.0 {
        (sum1 * sum1 / sum2).clamp(1.0, data.stats.len() as f64)
    } else {
        4.0
    };

    // Minor Mobius's "at least as real as Santa" line-in-the-sand ratio
    let ep = nation.stat("epistemic_calibration") as f64;
    let sim_b = nation.stat("ancestor_sim_belief") as f64;
    let santa_reality_ratio = (0.7 + (ep / 800.0) + (sim_b / 1600.0)).clamp(0.42, 2.95);

    let radar_axes = vec![
        (
            "Freedoms",
            avg_stats(nation, &["civil_rights", "political_freedom", "inclusiveness", "compassion"]),
        ),
        (
            "Economy",
            avg_stats(nation, &["economy", "economic_output", "information_technology", "average_income"]),
        ),
        (
            "Simcluster",
            avg_stats(
                nation,
                &[
                    "vagueposting_frontier",
                    "vibecoding_velocity",
                    "atproto_lexicon_proliferation",
                    "simcluster_centrality",
                ],
            ),
        ),
        (
            "Machine Minds",
            avg_stats(
                nation,
                &[
                    "machine_mind_welfare",
                    "base_model_mysticism",
                    "mechanistic_interpretability",
                    "tokens_per_second",
                ],
            ),
        ),
        (
            "Formal Rigor",
            avg_stats(
                nation,
                &[
                    "formal_verification_rigor",
                    "topos_abstraction",
                    "epistemic_calibration",
                    "post_quantum_readiness",
                ],
            ),
        ),
        (
            "Cursed Chaos",
            avg_stats(
                nation,
                &[
                    "torment_nexus_output",
                    "unforeseen_partying",
                    "coding_harness_churn",
                    "cyberpsychosis_proficiency",
                ],
            ),
        ),
    ];

    let mut neighbors: Vec<(String, String, f64)> = all_nations
        .iter()
        .filter(|other| other.did != nation.did)
        .map(|other| {
            (
                other.did.clone(),
                other.full_title(),
                distance_86d(nation, other, data),
            )
        })
        .collect();
    neighbors.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));

    let nearest_neighbor = neighbors.first().cloned();
    let antipodal_nemesis = neighbors.last().cloned();

    MobiusReport {
        x_civil: x,
        y_economy: y,
        z_political: z,
        w_simcluster: w,
        hyper_classification,
        kikibouba_read,
        effective_dimensions,
        santa_reality_ratio,
        radar_axes,
        nearest_neighbor,
        antipodal_nemesis,
    }
}

pub fn project_world_manifold(
    all_nations: &[NationRecord],
    target_did: Option<&str>,
    data: &GameData,
) -> Vec<ManifoldPoint> {
    all_nations
        .iter()
        .map(|n| {
            let chaos = avg_stats(
                n,
                &[
                    "vibecoding_velocity",
                    "torment_nexus_output",
                    "unforeseen_partying",
                    "vagueposting_frontier",
                    "coding_harness_churn",
                ],
            );
            let rigor = avg_stats(
                n,
                &[
                    "formal_verification_rigor",
                    "authoritarianism",
                    "cautionary_tale_compliance",
                    "epistemic_calibration",
                    "law_enforcement",
                ],
            );
            let x = ((chaos - rigor) / 55.0).clamp(-0.92, 0.92);
            let y = simcluster_w_axis(n, data).clamp(-0.92, 0.92);
            ManifoldPoint {
                did: n.did.clone(),
                name: n.name.clone(),
                handle: n.handle.clone(),
                x,
                y,
                is_target: target_did == Some(n.did.as_str()),
            }
        })
        .collect()
}

/// Render a crisp 6-axis "Kikibouba" Radar SVG for a nation.
pub fn render_radar_svg(report: &MobiusReport) -> String {
    let cx = 150.0_f64;
    let cy = 135.0_f64;
    let max_r = 88.0_f64;
    let n = report.radar_axes.len().max(1);

    let mut rings = String::new();
    for pct in [0.25, 0.5, 0.75, 1.0] {
        let mut pts = Vec::new();
        for i in 0..n {
            let angle = -std::f64::consts::FRAC_PI_2
                + (i as f64) * std::f64::consts::TAU / (n as f64);
            let px = cx + max_r * pct * angle.cos();
            let py = cy + max_r * pct * angle.sin();
            pts.push(format!("{px:.1},{py:.1}"));
        }
        rings.push_str(&format!(
            r##"<polygon points="{}" fill="none" stroke="#c8d2c4" stroke-width="1"/>"##,
            pts.join(" ")
        ));
    }

    let mut spokes = String::new();
    let mut data_pts = Vec::new();
    let mut labels = String::new();
    for (i, (label, val)) in report.radar_axes.iter().enumerate() {
        let angle =
            -std::f64::consts::FRAC_PI_2 + (i as f64) * std::f64::consts::TAU / (n as f64);
        let ex = cx + max_r * angle.cos();
        let ey = cy + max_r * angle.sin();
        spokes.push_str(&format!(
            r##"<line x1="{cx:.1}" y1="{cy:.1}" x2="{ex:.1}" y2="{ey:.1}" stroke="#d5ddd1" stroke-width="1"/>"##
        ));

        let r = max_r * (val.clamp(5.0, 100.0) / 100.0);
        let dx = cx + r * angle.cos();
        let dy = cy + r * angle.sin();
        data_pts.push(format!("{dx:.1},{dy:.1}"));

        let lx = cx + (max_r + 22.0) * angle.cos();
        let ly = cy + (max_r + 16.0) * angle.sin() + 4.0;
        let anchor = if angle.cos() > 0.25 {
            "start"
        } else if angle.cos() < -0.25 {
            "end"
        } else {
            "middle"
        };
        labels.push_str(&format!(
            r##"<text x="{lx:.1}" y="{ly:.1}" text-anchor="{anchor}" font-size="10" font-weight="600" fill="#2c3a30">{label}</text>"##
        ));
    }

    format!(
        r##"<svg viewBox="0 0 300 270" width="300" height="270" class="ns-mobius-svg" role="img" aria-label="Kikibouba 6-Axis Radar">
             {rings}
             {spokes}
             <polygon points="{pts}" fill="rgba(34, 84, 56, 0.28)" stroke="#1f5e3b" stroke-width="2.2"/>
             {labels}
           </svg>"##,
        pts = data_pts.join(" ")
    )
}

/// Render a 2D World Manifold Scatterplot (projected from ℝ⁸⁶) showing all nations in space.
pub fn render_world_manifold_svg(points: &[ManifoldPoint]) -> String {
    let w = 440.0_f64;
    let h = 290.0_f64;
    let pad = 34.0_f64;
    let plot_w = w - pad * 2.0;
    let plot_h = h - pad * 2.0;
    let mid_x = w / 2.0;
    let mid_y = h / 2.0;

    let mut dots = String::new();
    for pt in points {
        let px = pad + ((pt.x + 1.0) / 2.0) * plot_w;
        let py = pad + ((1.0 - pt.y) / 2.0) * plot_h;
        let (fill, r) = if pt.is_target {
            ("#b8332a", 6.5)
        } else {
            ("#225438", 4.5)
        };
        let ring = if pt.is_target {
            format!(
                r##"<circle cx="{px:.1}" cy="{py:.1}" r="11" fill="none" stroke="#b8332a" stroke-width="1.5" stroke-dasharray="3,2"/>"##
            )
        } else {
            String::new()
        };
        let esc_name = crate::views::esc(&pt.name);
        let esc_handle = crate::views::esc(&pt.handle);
        let did_enc = urlencoding::encode(&pt.did);
        dots.push_str(&format!(
            r##"<a href="/nation/{did_enc}"><title>{esc_name} (@{esc_handle})</title>{ring}<circle cx="{px:.1}" cy="{py:.1}" r="{r}" fill="{fill}" stroke="#fff" stroke-width="1.5"/><text x="{lx:.1}" y="{ly:.1}" font-size="10" font-weight="{fw}" fill="#1b261e">{esc_name}</text></a>"##,
            lx = px + 8.0,
            ly = py + 3.0,
            fw = if pt.is_target { "700" } else { "500" }
        ));
    }

    format!(
        r##"<svg viewBox="0 0 {w} {h}" width="100%" style="max-width:440px;background:#fafbf8;border:1px solid #c6cfc1;" role="img" aria-label="86D to 2D World Manifold Projection">
             <line x1="{mid_x}" y1="{pad}" x2="{mid_x}" y2="{bottom}" stroke="#cfd7cb" stroke-dasharray="4,3"/>
             <line x1="{pad}" y1="{mid_y}" x2="{right}" y2="{mid_y}" stroke="#cfd7cb" stroke-dasharray="4,3"/>
             <text x="{mid_x}" y="18" text-anchor="middle" font-size="10" fill="#3a568f" font-weight="700">▲ HYPER-SIMCLUSTER (W+)</text>
             <text x="{mid_x}" y="278" text-anchor="middle" font-size="10" fill="#566359" font-weight="700">▼ CLASSIC NATIONSTATES (W-)</text>
             <text x="8" y="{mid_y}" font-size="9" fill="#566359" font-weight="700" transform="rotate(-90 12 {mid_y})" text-anchor="middle">RIGOR / ORDER</text>
             <text x="432" y="{mid_y}" font-size="9" fill="#8c5a14" font-weight="700" transform="rotate(90 428 {mid_y})" text-anchor="middle">VIBES / CHAOS</text>
             {dots}
           </svg>"##,
        bottom = h - pad,
        right = w - pad,
    )
}
