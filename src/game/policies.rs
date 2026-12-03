use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoliciesFile {
    pub policies: Vec<PolicyDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyDef {
    pub id: String,
    pub pair_id: String,
    pub opposite_id: String,
    pub side: String,
    pub name: String,
    pub category: String,
    pub icon: String,
    pub description: String,
    pub overview_clause: String,
    pub auto_stat: Option<String>,
    pub auto_threshold: Option<i64>,
    pub auto_direction: Option<String>,
}

/// Evaluate automatic stat-triggered policies for a newly founded or updated nation,
/// without overwriting already-enacted policies or activating both sides of a bidirectional pair.
pub fn sync_threshold_policies(
    defs: &[PolicyDef],
    stats: &BTreeMap<String, i64>,
    current: &mut Vec<String>,
) {
    let mut active_set: HashSet<String> = current.iter().cloned().collect();
    let mut active_pairs: HashSet<String> = defs
        .iter()
        .filter(|p| active_set.contains(&p.id))
        .map(|p| p.pair_id.clone())
        .collect();

    for p in defs {
        if active_set.contains(&p.id) || active_pairs.contains(&p.pair_id) {
            continue;
        }
        let (Some(stat_id), Some(thresh), Some(dir)) =
            (&p.auto_stat, p.auto_threshold, &p.auto_direction)
        else {
            continue;
        };
        let val = *stats.get(stat_id).unwrap_or(&500);
        let triggered = match dir.as_str() {
            "above" => val >= thresh,
            "below" => val <= thresh,
            _ => false,
        };
        if triggered {
            current.push(p.id.clone());
            active_set.insert(p.id.clone());
            active_pairs.insert(p.pair_id.clone());
        }
    }
}

/// Explicitly enact a policy (e.g., from an issue option), cleanly removing its opposite pole if present.
pub fn enact_policy(defs: &[PolicyDef], current: &mut Vec<String>, policy_id: &str) -> bool {
    let Some(def) = defs.iter().find(|p| p.id == policy_id) else {
        return false;
    };
    current.retain(|id| id != &def.opposite_id && id != &def.id);
    current.insert(0, def.id.clone());
    true
}
