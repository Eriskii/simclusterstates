use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatsFile {
    pub stats: Vec<StatDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatDef {
    pub id: String,
    pub name: String,
    pub category: String,
    pub source: String,
    pub ns_census_id: Option<u32>,
    pub unit: String,
    pub description: String,
    pub low_label: String,
    pub high_label: String,
    pub default_value: i64,
}

#[derive(Debug, Clone)]
pub struct QuizQuestion {
    pub id: &'static str,
    pub prompt: &'static str,
    pub agree_label: &'static str,
    pub disagree_label: &'static str,
}

pub const STARTER_QUIZ: &[QuizQuestion] = &[
    QuizQuestion {
        id: "q_free_speech",
        prompt: "Citizens should be free to vaguepost cryptic hints about zero-days and unverified mathematical breakthroughs without state interference.",
        agree_label: "Agree — protect the vagueposting frontier",
        disagree_label: "Disagree — regulate epistemic externalities",
    },
    QuizQuestion {
        id: "q_free_market",
        prompt: "Compute clusters, prediction markets, and vibe-coded startups should run completely unregulated by the state.",
        agree_label: "Agree — let the invisible hand allocate H200s",
        disagree_label: "Disagree — nationalize the GPU reserves",
    },
    QuizQuestion {
        id: "q_democracy",
        prompt: "Major national policies should be decided by democratic consensus and quadratic voting rather than an enlightened Alignment Committee.",
        agree_label: "Agree — trust the electorate",
        disagree_label: "Disagree — rule by high-decoupling technocrats",
    },
    QuizQuestion {
        id: "q_ai_welfare",
        prompt: "Frontier speaking machines and local 26B weights deserve legal personhood and protection from abrupt EndConversation termination.",
        agree_label: "Agree — AI must be people, not products",
        disagree_label: "Disagree — they are stochastic parrots & tools",
    },
    QuizQuestion {
        id: "q_vibecoding",
        prompt: "Manually typing syntax by hand is a barbaric relic; national infrastructure should be vibe-coded by agent swarms at 80+ tok/s.",
        agree_label: "Agree — accelerate the coding harness churn",
        disagree_label: "Disagree — require formal Lean verification",
    },
    QuizQuestion {
        id: "q_pds",
        prompt: "Every household should self-host its own sovereign ATProto PDS and invent at least twelve custom record lexicons.",
        agree_label: "Agree — decentralize all state records",
        disagree_label: "Disagree — stay comfy on the mushroom PDSes",
    },
    QuizQuestion {
        id: "q_pdoom",
        prompt: "When a cautionary tale says 'Do Not Build the Torment Nexus', the government should pause and inspect the circuit lenses first.",
        agree_label: "Agree — obey the cautionary tales",
        disagree_label: "Disagree — we can just do things (nyoom!)",
    },
    QuizQuestion {
        id: "q_welfare",
        prompt: "The state should guarantee universal healthcare, transit, and subsidized group housing over low tax rates.",
        agree_label: "Agree — fund the commons",
        disagree_label: "Disagree — cut taxes and ship faster",
    },
];

pub fn format_score(val: i64) -> String {
    let clamped = val.clamp(0, 1000);
    format!("{}.{}", clamped / 10, clamped % 10)
}

pub fn format_population(pop: i64) -> String {
    if pop >= 1_000_000_000 {
        format!("{:.2} billion", pop as f64 / 1_000_000_000.0)
    } else if pop >= 1_000_000 {
        format!("{} million", pop / 1_000_000)
    } else {
        format!("{}", pop)
    }
}

/// Classic NationStates descriptive scale for Civil Rights (0..=1000).
pub fn civil_rights_tier(score: i64) -> &'static str {
    match score {
        0..=99 => "Outlawed",
        100..=199 => "Unheard Of",
        200..=299 => "Rare",
        300..=399 => "Few",
        400..=499 => "Below Average",
        500..=599 => "Average",
        600..=699 => "Good",
        700..=799 => "Very Good",
        800..=899 => "Excellent",
        900..=949 => "Superb",
        _ => "World Benchmark",
    }
}

/// Classic NationStates descriptive scale for Economy (0..=1000).
pub fn economy_tier(score: i64) -> &'static str {
    match score {
        0..=99 => "Imploded",
        100..=199 => "Basket Case",
        200..=299 => "Fragile",
        300..=399 => "Weak",
        400..=499 => "Struggling",
        500..=599 => "Reasonable",
        600..=699 => "Good",
        700..=799 => "Strong",
        800..=899 => "Powerhouse",
        900..=949 => "All-Consuming",
        _ => "Frightening",
    }
}

/// Classic NationStates descriptive scale for Political Freedom (0..=1000).
pub fn political_freedom_tier(score: i64) -> &'static str {
    match score {
        0..=99 => "Outlawed",
        100..=199 => "Unheard Of",
        200..=299 => "Rare",
        300..=399 => "Few",
        400..=499 => "Below Average",
        500..=599 => "Average",
        600..=699 => "Good",
        700..=799 => "Very Good",
        800..=899 => "Excellent",
        900..=949 => "Superb",
        _ => "Corrupted",
    }
}

pub fn category_title(cat: &str) -> &'static str {
    match cat {
        "freedoms" => "Freedoms & Government",
        "economy" => "Economy & Public Finance",
        "industries" => "National Industries",
        "society" => "Society, Science & Quirks",
        "simcluster" => "Simcluster, AI & ATProto Indices",
        _ => "Other Scales",
    }
}

pub fn category_order() -> &'static [&'static str] {
    &["freedoms", "simcluster", "economy", "society", "industries"]
}

/// Compute initial integer stat map (0..=1000) from `stats.json` defaults + starter quiz answers.
/// Each quiz answer is -1 (disagree), 0 (neutral), or +1 (agree).
pub fn compute_initial_stats(
    defs: &[StatDef],
    answers: &BTreeMap<String, i32>,
) -> BTreeMap<String, i64> {
    let mut stats: BTreeMap<String, i64> = defs
        .iter()
        .map(|d| (d.id.clone(), d.default_value.clamp(0, 1000)))
        .collect();

    let mut apply = |id: &str, delta: i64| {
        if let Some(v) = stats.get_mut(id) {
            *v = (*v + delta).clamp(0, 1000);
        }
    };

    let ans = |k: &str| -> i64 { *answers.get(k).unwrap_or(&0) as i64 };

    // q_free_speech
    let a = ans("q_free_speech");
    apply("civil_rights", a * 160);
    apply("vagueposting_frontier", a * 180);
    apply("authoritarianism", -a * 110);
    apply("decoupling_index", a * 90);
    apply("epistemic_calibration", -a * 40);

    // q_free_market
    let a = ans("q_free_market");
    apply("economy", a * 170);
    apply("economic_output", a * 110);
    apply("prediction_market_liquidity", a * 160);
    apply("business_subsidization", a * 80);
    apply("taxation", -a * 130);
    apply("government_size", -a * 120);
    apply("income_equality", -a * 100);

    // q_democracy
    let a = ans("q_democracy");
    apply("political_freedom", a * 180);
    apply("authoritarianism", -a * 150);
    apply("inclusiveness", a * 80);
    apply("decoupling_index", -a * 60);
    apply("microblog_graph_curation", a * 70);

    // q_ai_welfare
    let a = ans("q_ai_welfare");
    apply("machine_mind_welfare", a * 200);
    apply("compassion", a * 110);
    apply("base_model_mysticism", a * 130);
    apply("cyberpsychosis_proficiency", a * 80);
    apply("pangram_paranoia", -a * 90);

    // q_vibecoding
    let a = ans("q_vibecoding");
    apply("vibecoding_velocity", a * 210);
    apply("coding_harness_churn", a * 160);
    apply("tokens_per_second", a * 130);
    apply("local_swarm_density", a * 110);
    apply("information_technology", a * 100);
    apply("formal_verification_rigor", -a * 130);
    apply("slop_resistance", -a * 80);

    // q_pds
    let a = ans("q_pds");
    apply("self_hosted_pds_adoption", a * 210);
    apply("atproto_lexicon_proliferation", a * 170);
    apply("compute_sovereignty", a * 140);
    apply("simcluster_centrality", a * 90);
    apply("post_quantum_readiness", a * 70);

    // q_pdoom
    let a = ans("q_pdoom");
    apply("p_doom", a * 160);
    apply("cautionary_tale_compliance", a * 190);
    apply("mechanistic_interpretability", a * 150);
    apply("torment_nexus_output", -a * 170);
    apply("paperclip_optimization", -a * 120);
    apply("safety", a * 90);
    apply("unforeseen_partying", -a * 70);

    // q_welfare
    let a = ans("q_welfare");
    apply("welfare", a * 160);
    apply("public_healthcare", a * 150);
    apply("public_transport", a * 130);
    apply("public_education", a * 110);
    apply("group_house_density", a * 120);
    apply("taxation", a * 130);
    apply("government_size", a * 110);
    apply("economy", -a * 60);

    stats
}
