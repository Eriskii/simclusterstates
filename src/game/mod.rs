pub mod classification;
pub mod dimensions;
pub mod flags;
pub mod icons;
pub mod issues;
pub mod policies;
pub mod stats;

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::game::issues::{IssueBatchFile, IssueDef};
use crate::game::policies::{PoliciesFile, PolicyDef};
use crate::game::stats::{StatDef, StatsFile};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NamePools {
    pub classic_first_names: Vec<String>,
    pub classic_last_names: Vec<String>,
    pub simcluster_first_names: Vec<String>,
    pub simcluster_last_names: Vec<String>,
    pub specific_personas: Vec<String>,
    pub simcluster_handles: Vec<String>,
    pub ai_labs: Vec<String>,
    pub model_names: Vec<String>,
    pub group_houses: Vec<String>,
    pub substacks: Vec<String>,
    pub prediction_markets: Vec<String>,
    pub pds_hosts: Vec<String>,
    pub factions: Vec<String>,
    pub pretitles: Vec<String>,
    pub regions: Vec<String>,
    pub animals: Vec<String>,
    pub currencies: Vec<String>,
    pub religions: Vec<String>,
}

pub struct GameData {
    pub stats: Vec<StatDef>,
    pub stats_by_id: HashMap<String, usize>,
    pub policies: Vec<PolicyDef>,
    pub policies_by_id: HashMap<String, usize>,
    pub names: NamePools,
    pub issues: Vec<IssueDef>,
    pub issues_by_id: HashMap<String, usize>,
}

impl GameData {
    pub fn load(data_dir: &Path) -> Result<Self, String> {
        let stats_path = data_dir.join("stats.json");
        let stats_raw = fs::read_to_string(&stats_path)
            .map_err(|e| format!("failed reading {}: {e}", stats_path.display()))?;
        let stats_file: StatsFile = serde_json::from_str(&stats_raw)
            .map_err(|e| format!("failed parsing {}: {e}", stats_path.display()))?;

        let mut stats_by_id = HashMap::new();
        for (idx, s) in stats_file.stats.iter().enumerate() {
            stats_by_id.insert(s.id.clone(), idx);
        }

        let policies_path = data_dir.join("policies.json");
        let policies_raw = fs::read_to_string(&policies_path)
            .map_err(|e| format!("failed reading {}: {e}", policies_path.display()))?;
        let policies_file: PoliciesFile = serde_json::from_str(&policies_raw)
            .map_err(|e| format!("failed parsing {}: {e}", policies_path.display()))?;
        let mut policies_by_id = HashMap::new();
        for (idx, p) in policies_file.policies.iter().enumerate() {
            policies_by_id.insert(p.id.clone(), idx);
        }

        let names_path = data_dir.join("names.json");
        let names_raw = fs::read_to_string(&names_path)
            .map_err(|e| format!("failed reading {}: {e}", names_path.display()))?;
        let names: NamePools = serde_json::from_str(&names_raw)
            .map_err(|e| format!("failed parsing {}: {e}", names_path.display()))?;

        let issues_dir = data_dir.join("issues");
        let mut issue_files = Vec::new();
        if issues_dir.exists() {
            let entries = fs::read_dir(&issues_dir)
                .map_err(|e| format!("failed reading {}: {e}", issues_dir.display()))?;
            for entry in entries {
                let entry = entry.map_err(|e| e.to_string())?;
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) == Some("json") {
                    issue_files.push(path);
                }
            }
            issue_files.sort();
        }

        let mut issues = Vec::new();
        let mut issues_by_id = HashMap::new();
        for path in issue_files {
            let raw = fs::read_to_string(&path)
                .map_err(|e| format!("failed reading {}: {e}", path.display()))?;
            let batch: IssueBatchFile = serde_json::from_str(&raw)
                .map_err(|e| format!("failed parsing {}: {e}", path.display()))?;
            let batch_origin = batch.origin.clone();
            for mut issue in batch.issues {
                if issue.origin.is_empty() {
                    issue.origin = batch_origin.clone();
                }
                if issues_by_id.contains_key(&issue.id) {
                    return Err(format!("duplicate issue id '{}' in {}", issue.id, path.display()));
                }
                let idx = issues.len();
                issues_by_id.insert(issue.id.clone(), idx);
                issues.push(issue);
            }
        }

        Ok(Self {
            stats: stats_file.stats,
            stats_by_id,
            policies: policies_file.policies,
            policies_by_id,
            names,
            issues,
            issues_by_id,
        })
    }

    pub fn stat(&self, id: &str) -> Option<&StatDef> {
        self.stats_by_id.get(id).map(|&i| &self.stats[i])
    }

    pub fn policy(&self, id: &str) -> Option<&PolicyDef> {
        self.policies_by_id.get(id).map(|&i| &self.policies[i])
    }

    pub fn issue(&self, id: &str) -> Option<&IssueDef> {
        self.issues_by_id.get(id).map(|&i| &self.issues[i])
    }

    pub fn official_stat_count(&self) -> usize {
        self.stats.iter().filter(|s| s.source == "nationstates").count()
    }

    pub fn simcluster_stat_count(&self) -> usize {
        self.stats.iter().filter(|s| s.source == "simcluster").count()
    }

    pub fn classic_issue_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| i.origin == "classic_nationstates")
            .count()
    }

    pub fn simcluster_issue_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| i.origin != "classic_nationstates")
            .count()
    }
}
