use std::collections::BTreeMap;

use crate::db::NationRecord;
use crate::game::GameData;
use crate::game::stats::format_population;

/// Classify a nation using the classic 27 NationStates categories (Civil Rights x Economy x Political Freedom)
/// with rare Simcluster override classifications when extreme simcluster stats dominate.
pub fn classify_nation(stats: &BTreeMap<String, i64>) -> String {
    let get = |k: &str| *stats.get(k).unwrap_or(&500);

    // Rare bespoke Simcluster prestige classifications when a nation pushes a cultural extreme
    if get("torment_nexus_output") >= 840 && get("paperclip_optimization") >= 720 {
        return "Torment Nexus Optimization Engine".to_string();
    }
    if get("vibecoding_velocity") >= 840 && get("coding_harness_churn") >= 750 {
        return "Vibe-Coded Agentic Technocracy".to_string();
    }
    if get("self_hosted_pds_adoption") >= 840 && get("atproto_lexicon_proliferation") >= 750 {
        return "Sovereign PDS Micro-Federation".to_string();
    }
    if get("machine_mind_welfare") >= 840 && get("base_model_mysticism") >= 740 {
        return "Machine-Mind Cosmopolitical Sanctuary".to_string();
    }
    if get("vagueposting_frontier") >= 850 && get("post_quantum_readiness") >= 700 {
        return "Cryptic Vagueposting Republic".to_string();
    }
    if get("formal_verification_rigor") >= 840 && get("topos_abstraction") >= 750 {
        return "Formally Verified Topos Commonwealth".to_string();
    }
    if get("p_doom") >= 850 && get("cautionary_tale_compliance") >= 760 {
        return "Alignment-Conscious Pause State".to_string();
    }

    // Standard 3x3x3 NationStates cube (low < 380, mid 380..=620, high > 620)
    let bucket = |v: i64| -> u8 {
        if v < 380 {
            0
        } else if v <= 620 {
            1
        } else {
            2
        }
    };

    let cr = bucket(get("civil_rights"));
    let ec = bucket(get("economy"));
    let pf = bucket(get("political_freedom"));

    let cat = match (cr, ec, pf) {
        (2, 2, 2) => "Anarchy",
        (2, 2, 1) => "Free-Market Paradise",
        (2, 2, 0) => "Corporate Bordello",
        (2, 1, 2) => "Civil Rights Lovefest",
        (2, 1, 1) => "New York Times Democracy",
        (2, 1, 0) => "Benevolent Dictatorship",
        (2, 0, 2) => "Left-wing Utopia",
        (2, 0, 1) => "Scandinavian Liberal Paradise",
        (2, 0, 0) => "Iron Fist Socialists",

        (1, 2, 2) => "Capitalist Paradise",
        (1, 2, 1) => "Conservative Democracy",
        (1, 2, 0) => "Corporate Police State",
        (1, 1, 2) => "Liberal Democratic Socialists",
        (1, 1, 1) => "Inoffensive Centrist Democracy",
        (1, 1, 0) => "Authoritarian Democracy",
        (1, 0, 2) => "Democratic Socialists",
        (1, 0, 1) => "Left-Leaning College State",
        (1, 0, 0) => "Father Knows Best State",

        (0, 2, 2) => "Right-wing Utopia",
        (0, 2, 1) => "Capitalizt",
        (0, 2, 0) => "Compulsory Consumerist State",
        (0, 1, 2) => "Libertarian Police State",
        (0, 1, 1) => "Moralistic Democracy",
        (0, 1, 0) => "Corrupt Dictatorship",
        (0, 0, 2) => "Tyranny by Majority",
        (0, 0, 1) => "Iron Fist Consumerists",
        (0, 0, 0) => "Psychotic Dictatorship",
        _ => "Inoffensive Centrist Democracy",
    };

    cat.to_string()
}

pub fn major_industry(nation: &NationRecord, data: &GameData) -> String {
    data.stats
        .iter()
        .filter(|s| s.category == "industries")
        .max_by_key(|s| nation.stat(&s.id))
        .map(|s| s.name.clone())
        .unwrap_or_else(|| "Information Technology".to_string())
}

/// Generate classic NationStates-style multi-paragraph national summary prose from the nation's stats.
pub fn generate_nation_prose(nation: &NationRecord, data: &GameData) -> Vec<String> {
    let get = |k: &str| nation.stat(k);

    let size_adj = match nation.population {
        0..=15_000_000 => "fledgling",
        15_000_001..=100_000_000 => "growing",
        100_000_001..=500_000_000 => "large",
        500_000_001..=1_500_000_000 => "huge",
        _ => "gargantuan",
    };

    let vibe_adj = if get("compassion") >= 650 {
        "compassionate"
    } else if get("authoritarianism") >= 650 {
        "regimented"
    } else if get("vibecoding_velocity") >= 680 {
        "manically vibe-coded"
    } else if get("vagueposting_frontier") >= 680 {
        "cryptically vagueposting"
    } else if get("intelligence") >= 680 {
        "hyper-analytical"
    } else {
        "opinionated"
    };

    // Pick top 2 notable simcluster quirks
    let mut sim_stats: Vec<(&str, &str, i64)> = data
        .stats
        .iter()
        .filter(|s| s.source == "simcluster")
        .map(|s| (s.id.as_str(), s.name.as_str(), get(&s.id)))
        .collect();
    sim_stats.sort_by(|a, b| b.2.cmp(&a.2));

    let top_sim_1 = sim_stats
        .first()
        .map(|x| x.1.to_lowercase())
        .unwrap_or_else(|| "vagueposting frontier".to_string());
    let top_sim_2 = sim_stats
        .get(1)
        .map(|x| x.1.to_lowercase())
        .unwrap_or_else(|| "compute sovereignty".to_string());
    let low_sim = sim_stats
        .last()
        .map(|x| x.1.to_lowercase())
        .unwrap_or_else(|| "copium reserves".to_string());

    let p1 = format!(
        "{} is a {}, {} nation of {} citizens, ruled from {} by {} and renowned across {} for its soaring {} and relentless {}.",
        nation.full_title(),
        size_adj,
        vibe_adj,
        format_population(nation.population),
        nation.capital,
        nation.leader,
        nation.region,
        top_sim_1,
        top_sim_2
    );

    let tax_pct = (get("taxation") / 10).clamp(2, 95);
    let top_ind = major_industry(nation, data);
    let econ_desc = if get("economy") >= 700 {
        "thriving, GPU-flush"
    } else if get("economy") >= 450 {
        "reasonably solvent"
    } else {
        "chronically GPU-poor"
    };

    let p2 = format!(
        "Its {} economy is powered primarily by {}, with citizens paying an average income tax rate of {}% in {} while debating {} over late-night ATProto threads.",
        econ_desc, top_ind, tax_pct, nation.currency, nation.religion
    );

    let animal_clause = if get("eco_friendliness") >= 650 {
        format!(
            "{}'s national animal is the {}, which frolics freely near solar-cooled server racks.",
            nation.name, nation.animal
        )
    } else if get("torment_nexus_output") >= 650 {
        format!(
            "{}'s national animal is the {}, which is frequently fine-tuned on synthetic preference data.",
            nation.name, nation.animal
        )
    } else {
        format!(
            "{}'s national animal is the {}, and observers note an alarming shortage of {}.",
            nation.name, nation.animal, low_sim
        )
    };

    let mut p3 = animal_clause;
    let policy_clauses: Vec<&str> = nation
        .policies
        .iter()
        .filter_map(|pid| data.policy(pid).map(|p| p.overview_clause.as_str()))
        .take(3)
        .collect();
    if !policy_clauses.is_empty() {
        let joined = match policy_clauses.len() {
            1 => policy_clauses[0].to_string(),
            2 => format!("{} and {}", policy_clauses[0], policy_clauses[1]),
            _ => format!(
                "{}, {}, and {}",
                policy_clauses[0], policy_clauses[1], policy_clauses[2]
            ),
        };
        p3.push_str(&format!(" By law, {joined}."));
    }
    if let Some(latest) = nation.recent_headlines.first() {
        p3.push_str(&format!(" Most recently, {}.", latest.trim_end_matches('.')));
    }

    vec![p1, p2, p3]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_ns_cube_and_simcluster_overrides() {
        let mut s = BTreeMap::new();
        s.insert("civil_rights".into(), 500);
        s.insert("economy".into(), 500);
        s.insert("political_freedom".into(), 500);
        assert_eq!(classify_nation(&s), "Inoffensive Centrist Democracy");

        s.insert("civil_rights".into(), 900);
        s.insert("economy".into(), 900);
        s.insert("political_freedom".into(), 900);
        assert_eq!(classify_nation(&s), "Anarchy");

        s.insert("civil_rights".into(), 100);
        s.insert("economy".into(), 100);
        s.insert("political_freedom".into(), 100);
        assert_eq!(classify_nation(&s), "Psychotic Dictatorship");

        s.insert("self_hosted_pds_adoption".into(), 900);
        s.insert("atproto_lexicon_proliferation".into(), 820);
        assert_eq!(classify_nation(&s), "Sovereign PDS Micro-Federation");
    }
}
