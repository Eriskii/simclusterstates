use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::db::NationRecord;
use crate::game::{GameData, NamePools};
use crate::game::classification::{classify_nation, major_industry};
use crate::game::policies::{PolicyDef, enact_policy, sync_threshold_policies};
use crate::game::stats::format_population;

fn default_origin() -> String {
    "simcluster".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IssueBatchFile {
    pub batch: String,
    #[serde(default = "default_origin")]
    pub origin: String,
    pub issues: Vec<IssueDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IssueDef {
    pub id: String,
    #[serde(default)]
    pub origin: String,
    pub title: String,
    pub category: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub summary: String,
    pub options: Vec<IssueOption>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IssueOption {
    pub id: String,
    pub advisor: String,
    pub quote: String,
    pub headline: String,
    #[serde(default)]
    pub enacts_policy: Option<String>,
    pub effects: BTreeMap<String, i64>,
}

#[derive(Debug, Clone)]
pub struct RenderedIssue {
    pub id: String,
    pub origin: String,
    pub title: String,
    pub category: String,
    pub tags: Vec<String>,
    pub summary: String,
    pub options: Vec<RenderedOption>,
}

#[derive(Debug, Clone)]
pub struct RenderedOption {
    pub id: String,
    pub advisor: String,
    pub quote: String,
    pub headline: String,
    pub enacts_policy: Option<String>,
    pub effects: BTreeMap<String, i64>,
}

/// Deterministic fast PRNG (SplitMix64) so an issue renders with consistent random names
/// across its summary, advisors, quotes, and chosen headline for a given (nation, issue, seed).
struct SplitMix64(u64);

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9e3779b97f4a7c15))
    }

    fn next_u64(&mut self) -> u64 {
        let mut z = self.0;
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    fn pick<'a>(&mut self, items: &'a [String], fallback: &'a str) -> &'a str {
        if items.is_empty() {
            fallback
        } else {
            let idx = (self.next_u64() as usize) % items.len();
            &items[idx]
        }
    }
}

fn fnv1a_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Generate a NationStates-style random name with a strong simcluster bend:
/// blends classic NS satirical names, simcluster-bent names, and occasional persona riffs.
fn generate_ns_simcluster_name(rng: &mut SplitMix64, pools: &NamePools) -> String {
    let roll = rng.next_u64() % 100;
    if roll < 45 {
        // Simcluster first + Simcluster last (e.g., "Vespera Shoggoth", "Thaddeus Voronoi")
        let f = rng.pick(&pools.simcluster_first_names, "Thaddeus");
        let l = rng.pick(&pools.simcluster_last_names, "Bayes");
        format!("{f} {l}")
    } else if roll < 75 {
        // Classic NationStates first + Simcluster last (or vice versa)
        if rng.next_u64() % 2 == 0 {
            let f = rng.pick(&pools.classic_first_names, "Barnaby");
            let l = rng.pick(&pools.simcluster_last_names, "Norvid");
            format!("{f} {l}")
        } else {
            let f = rng.pick(&pools.simcluster_first_names, "Tamsin");
            let l = rng.pick(&pools.classic_last_names, "Snodgrass");
            format!("{f} {l}")
        }
    } else if roll < 90 {
        // Pure classic NationStates random citizen name
        let f = rng.pick(&pools.classic_first_names, "Clemens");
        let l = rng.pick(&pools.classic_last_names, "Pundit");
        format!("{f} {l}")
    } else {
        // Specific simcluster persona / archetype
        rng.pick(&pools.specific_personas, "Dr. Minor Mobius").to_string()
    }
}

fn derive_demonym(name: &str) -> (String, String) {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return ("Simclusterian".to_string(), "Simclusterians".to_string());
    }
    let lower = trimmed.to_lowercase();
    let singular = if lower.ends_with('a') {
        format!("{trimmed}n")
    } else if lower.ends_with("ia") {
        format!("{trimmed}n")
    } else if lower.ends_with('e') {
        format!("{trimmed}an")
    } else if lower.ends_with('y') && trimmed.len() > 2 {
        format!("{}ian", &trimmed[..trimmed.len() - 1])
    } else {
        format!("{trimmed}ian")
    };
    let plural = format!("{singular}s");
    (singular, plural)
}

fn pluralize_simple(word: &str) -> String {
    let w = word.trim();
    if w.is_empty() {
        return "units".to_string();
    }
    let l = w.to_lowercase();
    if l.ends_with('s') || l.ends_with('x') || l.ends_with("ch") || l.ends_with("sh") {
        format!("{w}es")
    } else if l.ends_with('y') && w.len() > 2 && !matches!(l.as_bytes()[l.len() - 2], b'a' | b'e' | b'i' | b'o' | b'u') {
        format!("{}ies", &w[..w.len() - 1])
    } else {
        format!("{w}s")
    }
}

struct MacroTable {
    replacements: Vec<(&'static str, String)>,
}

impl MacroTable {
    fn build(nation: &NationRecord, issue_id: &str, seed: u64, data: &GameData) -> Self {
        let combined_seed = seed ^ fnv1a_hash(&nation.did) ^ fnv1a_hash(issue_id);
        let mut rng = SplitMix64::new(combined_seed);
        let pools = &data.names;

        let (demonym, demonym_plural) = derive_demonym(&nation.name);
        let currency_plural = pluralize_simple(&nation.currency);
        let animal_plural = pluralize_simple(&nation.animal);
        let maj_ind = major_industry(nation, data);

        let rn1 = generate_ns_simcluster_name(&mut rng, pools);
        let rn2 = generate_ns_simcluster_name(&mut rng, pools);
        let rn3 = generate_ns_simcluster_name(&mut rng, pools);
        let rn4 = generate_ns_simcluster_name(&mut rng, pools);
        let rn5 = generate_ns_simcluster_name(&mut rng, pools);

        let sh1 = rng.pick(&pools.simcluster_handles, "@gracekind.net").to_string();
        let sh2 = rng.pick(&pools.simcluster_handles, "@norvid-studies.bsky.social").to_string();
        let sh3 = rng.pick(&pools.simcluster_handles, "@eriskii.net").to_string();

        let fig = rng.pick(&pools.specific_personas, "Prof. Croisshauntology").to_string();
        let ailab = rng.pick(&pools.ai_labs, "Anthropic-Adjacent Research Collective").to_string();
        let ailab2 = rng.pick(&pools.ai_labs, "Paperclip Dynamics").to_string();
        let model = rng.pick(&pools.model_names, "ErisInky-26B-v2").to_string();
        let model2 = rng.pick(&pools.model_names, "Claude 5.5 Opus-Base").to_string();
        let ghouse = rng.pick(&pools.group_houses, "The Bayesian Manor").to_string();
        let substack = rng.pick(&pools.substacks, "Notes from the Vagueposting Frontier").to_string();
        let market = rng.pick(&pools.prediction_markets, "Manifold-of-Manifolds").to_string();
        let pds = rng.pick(&pools.pds_hosts, "amanita.us-east.host.bsky.network").to_string();
        let faction1 = rng.pick(&pools.factions, "The Base-Model Purists").to_string();
        let faction2 = rng.pick(&pools.factions, "The High-Decouplers").to_string();

        let replacements = vec![
            ("@@FULLNAME@@", nation.full_title()),
            ("@@NAME@@", nation.name.clone()),
            ("@@DEMONYMPLURAL@@", demonym_plural),
            ("@@DEMONYM@@", demonym),
            ("@@CAPITAL@@", nation.capital.clone()),
            ("@@LEADER@@", nation.leader.clone()),
            ("@@CURRENCYPLURAL@@", currency_plural),
            ("@@CURRENCY@@", nation.currency.clone()),
            ("@@ANIMALPLURAL@@", animal_plural),
            ("@@ANIMAL@@", nation.animal.clone()),
            ("@@FAITH@@", nation.religion.clone()),
            ("@@REGION@@", nation.region.clone()),
            ("@@POPULATION@@", format_population(nation.population)),
            ("@@MAJORINDUSTRY@@", maj_ind),
            ("@@HANDLE@@", format!("@{}", nation.handle.trim_start_matches('@'))),
            ("@@RANDOMNAME1@@", rn1.clone()),
            ("@@RANDOMNAME2@@", rn2),
            ("@@RANDOMNAME3@@", rn3),
            ("@@RANDOMNAME4@@", rn4),
            ("@@RANDOMNAME5@@", rn5),
            ("@@RANDOMNAME@@", rn1),
            ("@@SIMHANDLE1@@", sh1.clone()),
            ("@@SIMHANDLE2@@", sh2),
            ("@@SIMHANDLE3@@", sh3),
            ("@@SIMHANDLE@@", sh1),
            ("@@SPECIFICFIGURE@@", fig),
            ("@@AILAB1@@", ailab.clone()),
            ("@@AILAB2@@", ailab2),
            ("@@AILAB@@", ailab),
            ("@@MODELNAME1@@", model.clone()),
            ("@@MODELNAME2@@", model2),
            ("@@MODELNAME@@", model),
            ("@@GROUPHOUSE@@", ghouse),
            ("@@SUBSTACK@@", substack),
            ("@@PREDICTIONMARKET@@", market),
            ("@@PDSHOST@@", pds),
            ("@@FACTION1@@", faction1.clone()),
            ("@@FACTION2@@", faction2),
            ("@@FACTION@@", faction1),
        ];

        Self { replacements }
    }

    fn apply(&self, input: &str) -> String {
        let mut out = input.to_string();
        for (pat, val) in &self.replacements {
            if out.contains(pat) {
                out = out.replace(pat, val);
            }
        }
        out
    }
}

pub fn render_issue(
    issue: &IssueDef,
    nation: &NationRecord,
    seed: u64,
    data: &GameData,
) -> RenderedIssue {
    let table = MacroTable::build(nation, &issue.id, seed, data);
    RenderedIssue {
        id: issue.id.clone(),
        origin: if issue.origin.is_empty() {
            "simcluster".to_string()
        } else {
            issue.origin.clone()
        },
        title: table.apply(&issue.title),
        category: issue.category.clone(),
        tags: issue.tags.clone(),
        summary: table.apply(&issue.summary),
        options: issue
            .options
            .iter()
            .map(|o| RenderedOption {
                id: o.id.clone(),
                advisor: table.apply(&o.advisor),
                quote: table.apply(&o.quote),
                headline: table.apply(&o.headline),
                enacts_policy: o.enacts_policy.clone(),
                effects: o.effects.clone(),
            })
            .collect(),
    }
}

/// Apply an issue decision to a NationRecord in-place, returning applied stat deltas and any newly enacted policy ID.
pub fn apply_decision(
    nation: &mut NationRecord,
    option: &RenderedOption,
    policy_defs: &[PolicyDef],
    now_iso: &str,
) -> (BTreeMap<String, i64>, Option<String>) {
    let mut applied = BTreeMap::new();
    for (stat_id, &delta) in &option.effects {
        let cur = *nation.stats.get(stat_id).unwrap_or(&500);
        let next = (cur + delta).clamp(0, 1000);
        let actual_delta = next - cur;
        nation.stats.insert(stat_id.clone(), next);
        if actual_delta != 0 {
            applied.insert(stat_id.clone(), actual_delta);
        }
    }

    let mut enacted = None;
    if let Some(ref pid) = option.enacts_policy {
        if enact_policy(policy_defs, &mut nation.policies, pid) {
            enacted = Some(pid.clone());
        }
    }
    sync_threshold_policies(policy_defs, &nation.stats, &mut nation.policies);

    nation.issues_answered += 1;
    // NationStates-style steady population growth with slight health/economy factor
    let health = nation.stat("health");
    let econ = nation.stat("economy");
    let growth = 1_500_000 + ((health + econ) * 1_500);
    nation.population = (nation.population + growth).max(1_000_000);
    nation.classification = classify_nation(&nation.stats);
    nation.recent_headlines.insert(0, option.headline.clone());
    nation.recent_headlines.truncate(15);
    nation.updated_at = now_iso.to_string();

    (applied, enacted)
}
