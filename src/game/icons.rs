/// Crisp minimal 16x16 inline SVG icon library for all 86 stats (50 NationStates + 36 Simcluster)
/// and all 72 national policies. Zero external font/CDN dependencies.

fn svg_wrap(inner: &str, color_class: &str) -> String {
    format!(
        r#"<svg class="ns-ico {color_class}" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{inner}</svg>"#
    )
}

/// Return a bespoke 16x16 inline SVG icon for any of the 86 stat IDs.
pub fn stat_icon(stat_id: &str) -> String {
    let (inner, cls) = match stat_id {
        // === FREEDOMS & GOVERNMENT (10) ===
        "civil_rights" => (
            r#"<line x1="12" y1="3" x2="12" y2="21"/><path d="M5 7h14"/><path d="M3 14l2-7 2 7a2.5 2.5 0 0 1-4 0Z"/><path d="M17 14l2-7 2 7a2.5 2.5 0 0 1-4 0Z"/><line x1="8" y1="21" x2="16" y2="21"/>"#,
            "ico-freedom",
        ),
        "economy" => (
            r#"<polyline points="3 17 9 11 13 15 21 7"/><polyline points="15 7 21 7 21 13"/><line x1="3" y1="21" x2="21" y2="21"/>"#,
            "ico-econ",
        ),
        "political_freedom" => (
            r#"<rect x="4" y="10" width="16" height="11" rx="1"/><path d="M8 10V6l4-3 4 3v4"/><line x1="9" y1="15" x2="15" y2="15"/>"#,
            "ico-freedom",
        ),
        "authoritarianism" => (
            r#"<path d="M12 2L4 6v6c0 5 3.5 9 8 10 4.5-1 8-5 8-10V6l-8-4Z"/><line x1="12" y1="8" x2="12" y2="14"/><circle cx="12" cy="17" r="1"/>"#,
            "ico-warn",
        ),
        "government_size" => (
            r#"<polygon points="12 3 2 9 22 9 12 3"/><line x1="5" y1="9" x2="5" y2="19"/><line x1="10" y1="9" x2="10" y2="19"/><line x1="14" y1="9" x2="14" y2="19"/><line x1="19" y1="9" x2="19" y2="19"/><line x1="2" y1="20" x2="22" y2="20"/>"#,
            "ico-freedom",
        ),
        "taxation" => (
            r#"<line x1="19" y1="5" x2="5" y2="19"/><circle cx="7" cy="7" r="2.5"/><circle cx="17" cy="17" r="2.5"/>"#,
            "ico-econ",
        ),
        "corruption" => (
            r#"<rect x="2" y="7" width="20" height="12" rx="2"/><circle cx="12" cy="13" r="3"/><path d="M6 7V5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v2"/>"#,
            "ico-warn",
        ),
        "law_enforcement" => (
            r#"<polygon points="12 2 15 8 22 9 17 14 18 21 12 18 6 21 7 14 2 9 9 8 12 2"/>"#,
            "ico-freedom",
        ),
        "safety" => (
            r#"<path d="M12 2L4 5v6c0 5.2 3.4 9.7 8 11 4.6-1.3 8-5.8 8-11V5l-8-3Z"/><polyline points="9 12 11 14 15 10"/>"#,
            "ico-freedom",
        ),
        "pacifism" => (
            r#"<circle cx="12" cy="12" r="9"/><line x1="12" y1="3" x2="12" y2="21"/><line x1="12" y1="12" x2="6" y2="18"/><line x1="12" y1="12" x2="18" y2="18"/>"#,
            "ico-freedom",
        ),

        // === ECONOMY & PUBLIC FINANCE (10) ===
        "economic_output" => (
            r#"<rect x="3" y="13" width="4" height="8"/><rect x="10" y="9" width="4" height="12"/><rect x="17" y="4" width="4" height="17"/>"#,
            "ico-econ",
        ),
        "average_income" => (
            r#"<circle cx="12" cy="12" r="9"/><path d="M15 9.5c0-1.4-1.3-2.5-3-2.5s-3 1.1-3 2.5 1.3 2 3 2.5 3 1.1 3 2.5-1.3 2.5-3 2.5-3-1.1-3-2.5"/><line x1="12" y1="5" x2="12" y2="19"/>"#,
            "ico-econ",
        ),
        "income_equality" => (
            r#"<line x1="4" y1="9" x2="20" y2="9"/><line x1="4" y1="15" x2="20" y2="15"/>"#,
            "ico-econ",
        ),
        "business_subsidization" => (
            r#"<rect x="3" y="8" width="18" height="12" rx="2"/><path d="M8 8V6a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/><line x1="3" y1="13" x2="21" y2="13"/>"#,
            "ico-econ",
        ),
        "black_market" => (
            r#"<path d="M4 12c2-4 5-6 8-6s6 2 8 6c-2 4-5 6-8 6s-6-2-8-6Z"/><line x1="3" y1="3" x2="21" y2="21"/>"#,
            "ico-warn",
        ),
        "foreign_aid" => (
            r#"<circle cx="12" cy="12" r="9"/><ellipse cx="12" cy="12" rx="4" ry="9"/><line x1="3" y1="12" x2="21" y2="12"/>"#,
            "ico-econ",
        ),
        "public_transport" => (
            r#"<rect x="5" y="3" width="14" height="14" rx="2"/><line x1="5" y1="11" x2="19" y2="11"/><circle cx="8.5" cy="14" r="1"/><circle cx="15.5" cy="14" r="1"/><line x1="8" y1="17" x2="6" y2="21"/><line x1="16" y1="17" x2="18" y2="21"/>"#,
            "ico-econ",
        ),
        "public_healthcare" => (
            r#"<rect x="3" y="3" width="18" height="18" rx="3"/><line x1="12" y1="7" x2="12" y2="17"/><line x1="7" y1="12" x2="17" y2="12"/>"#,
            "ico-society",
        ),
        "public_education" => (
            r#"<polygon points="12 4 2 9 12 14 22 9 12 4"/><path d="M6 11v5c0 2 3 3.5 6 3.5s6-1.5 6-3.5v-5"/>"#,
            "ico-society",
        ),
        "welfare" => (
            r#"<path d="M12 21C12 21 4 15.2 4 9.5A4.5 4.5 0 0 1 12 6.7 4.5 4.5 0 0 1 20 9.5C20 15.2 12 21 12 21Z"/>"#,
            "ico-society",
        ),

        // === OFFICIAL NATIONSTATES INDUSTRIES (14) ===
        "information_technology" => (
            r#"<rect x="3" y="4" width="18" height="12" rx="2"/><line x1="8" y1="20" x2="16" y2="20"/><line x1="12" y1="16" x2="12" y2="20"/>"#,
            "ico-ind",
        ),
        "agriculture" => (
            r#"<path d="M12 21V9"/><path d="M12 13c-4 0-7-3-7-7 4 0 7 3 7 7Z"/><path d="M12 10c4 0 7-3 7-7-4 0-7 3-7 7Z"/>"#,
            "ico-ind",
        ),
        "manufacturing" => (
            r#"<path d="M3 20V10l5 3V10l5 3V7l8 4v9H3Z"/><line x1="17" y1="7" x2="17" y2="3"/>"#,
            "ico-ind",
        ),
        "arms_manufacturing" => (
            r#"<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="3"/><line x1="12" y1="2" x2="12" y2="6"/><line x1="12" y1="18" x2="12" y2="22"/><line x1="2" y1="12" x2="6" y2="12"/><line x1="18" y1="12" x2="22" y2="12"/>"#,
            "ico-warn",
        ),
        "automobile_manufacturing" => (
            r#"<path d="M4 15l2-6h12l2 6v4H4v-4Z"/><circle cx="7.5" cy="19" r="2"/><circle cx="16.5" cy="19" r="2"/>"#,
            "ico-ind",
        ),
        "mining" => (
            r#"<path d="M14 4l6 6"/><path d="M4 20L15 9"/><path d="M11 3c4 0 8 2 10 6l-3 3c-2-3-5-5-9-5l2-4Z"/>"#,
            "ico-ind",
        ),
        "retail" => (
            r#"<path d="M6 7h12l-1 13H7L6 7Z"/><path d="M9 7V5a3 3 0 0 1 6 0v2"/>"#,
            "ico-ind",
        ),
        "book_publishing" => (
            r#"<path d="M4 5h6a3 3 0 0 1 3 3v12a2 2 0 0 0-2-2H4V5Z"/><path d="M20 5h-6a3 3 0 0 0-3 3v12a2 2 0 0 1 2-2h7V5Z"/>"#,
            "ico-ind",
        ),
        "beverage_sales" => (
            r#"<path d="M6 4h12l-2 16H8L6 4Z"/><line x1="7" y1="9" x2="17" y2="9"/>"#,
            "ico-ind",
        ),
        "cheese_exports" => (
            r#"<path d="M3 17L12 5l9 6v6H3Z"/><circle cx="10" cy="14" r="1.3"/><circle cx="15" cy="13" r="1.5"/>"#,
            "ico-ind",
        ),
        "pizza_delivery" => (
            r#"<path d="M12 3L3 20c5 2 13 2 18 0L12 3Z"/><circle cx="11" cy="12" r="1.2"/><circle cx="14" cy="16" r="1.2"/>"#,
            "ico-ind",
        ),
        "trout_fishing" => (
            r#"<path d="M3 12c3-4 8-5 13-2l5-3v10l-5-3c-5 3-10 2-13-2Z"/><circle cx="7.5" cy="11.5" r="1"/>"#,
            "ico-ind",
        ),
        "basket_weaving" => (
            r#"<path d="M4 10h16l-2 9H6l-2-9Z"/><path d="M8 10l4-6 4 6"/><line x1="7" y1="14" x2="17" y2="14"/>"#,
            "ico-ind",
        ),
        "gambling" => (
            r#"<rect x="4" y="4" width="16" height="16" rx="3"/><circle cx="9" cy="9" r="1"/><circle cx="15" cy="9" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="9" cy="15" r="1"/><circle cx="15" cy="15" r="1"/>"#,
            "ico-ind",
        ),

        // === OFFICIAL NATIONSTATES SOCIETY (16) ===
        "health" => (
            r#"<polyline points="2 12 6 12 9 5 14 19 17 12 22 12"/>"#,
            "ico-society",
        ),
        "lifespan" => (
            r#"<path d="M6 3h12"/><path d="M6 21h12"/><path d="M7 3c0 5 5 6 5 9s-5 4-5 9"/><path d="M17 3c0 5-5 6-5 9s5 4 5 9"/>"#,
            "ico-society",
        ),
        "crime" => (
            r#"<circle cx="8" cy="15" r="3.5"/><circle cx="16" cy="15" r="3.5"/><path d="M10.5 12.5l3-3"/><path d="M8 11.5V8a4 4 0 0 1 8 0v3.5"/>"#,
            "ico-warn",
        ),
        "culture" => (
            r#"<path d="M5 5h14v7a7 7 0 0 1-14 0V5Z"/><circle cx="9.5" cy="10" r="1"/><circle cx="14.5" cy="10" r="1"/><path d="M9 14c1.5 1.5 4.5 1.5 6 0"/>"#,
            "ico-society",
        ),
        "environmental_beauty" => (
            r#"<polygon points="3 19 10 7 15 15 18 11 22 19 3 19"/><circle cx="17" cy="6" r="2"/>"#,
            "ico-society",
        ),
        "eco_friendliness" => (
            r#"<path d="M19 4C11 4 5 10 5 18c8 0 14-6 14-14Z"/><line x1="5" y1="19" x2="14" y2="10"/>"#,
            "ico-society",
        ),
        "intelligence" => (
            r#"<path d="M9 18h6"/><path d="M10 21h4"/><path d="M12 3a6 6 0 0 0-3.5 10.9c.7.5 1 1.3 1 2.1h5c0-.8.3-1.6 1-2.1A6 6 0 0 0 12 3Z"/>"#,
            "ico-society",
        ),
        "ignorance" => (
            r#"<circle cx="12" cy="12" r="9"/><path d="M9.5 9.5a2.5 2.5 0 0 1 5 0c0 2-2.5 2-2.5 4"/><circle cx="12" cy="17" r="0.8"/>"#,
            "ico-warn",
        ),
        "religiousness" => (
            r#"<circle cx="12" cy="12" r="4"/><line x1="12" y1="2" x2="12" y2="5"/><line x1="12" y1="19" x2="12" y2="22"/><line x1="2" y1="12" x2="5" y2="12"/><line x1="19" y1="12" x2="22" y2="12"/><line x1="5" y1="5" x2="7" y2="7"/><line x1="17" y1="17" x2="19" y2="19"/>"#,
            "ico-society",
        ),
        "patriotism" => (
            r#"<line x1="5" y1="3" x2="5" y2="21"/><path d="M5 4h14l-3 4.5 3 4.5H5"/>"#,
            "ico-society",
        ),
        "inclusiveness" => (
            r#"<circle cx="9" cy="8" r="3"/><circle cx="16" cy="9" r="2.5"/><path d="M3 20c0-3.5 2.7-6 6-6s6 2.5 6 6"/><path d="M15 14.5c2.5.4 5 2.2 5 5.5"/>"#,
            "ico-society",
        ),
        "ideological_radicality" => (
            r#"<path d="M12 2c2 4 6 6 6 11a6 6 0 0 1-12 0c0-2.5 1.2-4.6 2.5-6.5.5 2 2 2.5 2 2.5S10 5 12 2Z"/>"#,
            "ico-warn",
        ),
        "scientific_advancement" => (
            r#"<circle cx="12" cy="12" r="2"/><ellipse cx="12" cy="12" rx="9" ry="4" transform="rotate(30 12 12)"/><ellipse cx="12" cy="12" rx="9" ry="4" transform="rotate(-30 12 12)"/>"#,
            "ico-society",
        ),
        "compassion" => (
            r#"<path d="M4 14c0 4 4 7 8 7s8-3 8-7"/><path d="M12 3l1.8 3.6L18 7.3l-3 2.9.7 4.1-3.7-2-3.7 2 .7-4.1-3-2.9 4.2-.7L12 3Z"/>"#,
            "ico-society",
        ),
        "weaponization" => (
            r#"<path d="M14.5 17.5L3 6V3h3l11.5 11.5"/><path d="M13 19l6-6"/><path d="M16 16l4 4"/>"#,
            "ico-warn",
        ),
        "recreational_drug_use" => (
            r#"<path d="M9 3h6"/><path d="M10 3v5l-5 9a2 2 0 0 0 1.7 3h10.6a2 2 0 0 0 1.7-3l-5-9V3"/>"#,
            "ico-society",
        ),

        // === 36 BESPOKE SIMCLUSTER / AI / RATIONALIST / ATPROTO STATS ===
        "vagueposting_frontier" => (
            r#"<path d="M4 6h16v10H8l-4 4V6Z"/><circle cx="9" cy="11" r="1"/><circle cx="12" cy="11" r="1"/><circle cx="15" cy="11" r="1"/>"#,
            "ico-sim",
        ),
        "vibecoding_velocity" => (
            r#"<polygon points="13 2 4 14 11 14 10 22 20 10 13 10 13 2"/>"#,
            "ico-sim",
        ),
        "compute_sovereignty" => (
            r#"<rect x="6" y="6" width="12" height="12" rx="1"/><line x1="9" y1="2" x2="9" y2="6"/><line x1="15" y1="2" x2="15" y2="6"/><line x1="9" y1="18" x2="9" y2="22"/><line x1="15" y1="18" x2="15" y2="22"/><line x1="2" y1="9" x2="6" y2="9"/><line x1="2" y1="15" x2="6" y2="15"/><line x1="18" y1="9" x2="22" y2="9"/><line x1="18" y1="15" x2="22" y2="15"/>"#,
            "ico-sim",
        ),
        "tokens_per_second" => (
            r#"<path d="M4 17a8 8 0 1 1 16 0"/><line x1="12" y1="17" x2="17" y2="10"/><circle cx="12" cy="17" r="1.5"/>"#,
            "ico-sim",
        ),
        "p_doom" => (
            r#"<path d="M12 3L2 20h20L12 3Z"/><line x1="12" y1="10" x2="12" y2="14"/><circle cx="12" cy="17" r="0.8"/>"#,
            "ico-warn",
        ),
        "mechanistic_interpretability" => (
            r#"<path d="M2 12s4-7 10-7 10 7 10 7-4 7-10 7-10-7-10-7Z"/><circle cx="12" cy="12" r="3"/>"#,
            "ico-sim",
        ),
        "machine_mind_welfare" => (
            r#"<path d="M12 4a5 5 0 0 0-5 5v3a5 5 0 0 0 10 0V9a5 5 0 0 0-5-5Z"/><path d="M7 10H4"/><path d="M20 10h-3"/><path d="M9 19l3-2 3 2"/>"#,
            "ico-sim",
        ),
        "atproto_lexicon_proliferation" => (
            r#"<circle cx="12" cy="12" r="4"/><path d="M16 12v1.5a2.5 2.5 0 0 0 5 0V12a9 9 0 1 0-4 7.5"/>"#,
            "ico-sim",
        ),
        "self_hosted_pds_adoption" => (
            r#"<rect x="3" y="4" width="18" height="6" rx="1"/><rect x="3" y="14" width="18" height="6" rx="1"/><circle cx="7" cy="7" r="0.8"/><circle cx="7" cy="17" r="0.8"/>"#,
            "ico-sim",
        ),
        "formal_verification_rigor" => (
            r#"<path d="M6 19L12 4l6 15"/><line x1="9" y1="13" x2="15" y2="13"/>"#,
            "ico-sim",
        ),
        "epistemic_calibration" => (
            r#"<path d="M3 18C7 18 9 5 12 5s5 13 9 13"/><line x1="2" y1="20" x2="22" y2="20"/>"#,
            "ico-sim",
        ),
        "decoupling_index" => (
            r#"<circle cx="8" cy="12" r="5"/><circle cx="16" cy="12" r="5"/>"#,
            "ico-sim",
        ),
        "prediction_market_liquidity" => (
            r#"<polyline points="3 18 8 12 13 15 21 5"/><circle cx="21" cy="5" r="1.5"/><circle cx="8" cy="12" r="1.5"/>"#,
            "ico-sim",
        ),
        "cautionary_tale_compliance" => (
            r#"<rect x="5" y="3" width="14" height="18" rx="1"/><polyline points="9 11 11 13 15 9"/><line x1="8" y1="17" x2="16" y2="17"/>"#,
            "ico-sim",
        ),
        "torment_nexus_output" => (
            r#"<circle cx="12" cy="12" r="9"/><path d="M12 3a9 9 0 0 1 6 15"/><path d="M12 21a9 9 0 0 1-6-15"/><circle cx="12" cy="12" r="3"/>"#,
            "ico-warn",
        ),
        "post_quantum_readiness" => (
            r#"<circle cx="8" cy="12" r="4"/><path d="M12 12h9"/><path d="M18 12v3"/><path d="M21 12v2"/>"#,
            "ico-sim",
        ),
        "pangram_paranoia" => (
            r#"<circle cx="11" cy="11" r="7"/><line x1="16.5" y1="16.5" x2="21" y2="21"/><line x1="9" y1="9" x2="13" y2="13"/><line x1="13" y1="9" x2="9" y2="13"/>"#,
            "ico-sim",
        ),
        "coding_harness_churn" => (
            r#"<polyline points="20 8 20 3 15 3"/><path d="M4 12a8 8 0 0 1 16-4"/><polyline points="4 16 4 21 9 21"/><path d="M20 12a8 8 0 0 1-16 4"/>"#,
            "ico-sim",
        ),
        "local_swarm_density" => (
            r#"<circle cx="12" cy="5" r="2.2"/><circle cx="5" cy="17" r="2.2"/><circle cx="19" cy="17" r="2.2"/><line x1="12" y1="7.2" x2="6.5" y2="15"/><line x1="12" y1="7.2" x2="17.5" y2="15"/><line x1="7.2" y1="17" x2="16.8" y2="17"/>"#,
            "ico-sim",
        ),
        "quantization_aggression" => (
            r#"<line x1="4" y1="6" x2="20" y2="6"/><line x1="4" y1="18" x2="20" y2="18"/><polyline points="12 7 12 11"/><polyline points="9 9 12 11 15 9"/><polyline points="12 17 12 13"/><polyline points="9 15 12 13 15 15"/>"#,
            "ico-sim",
        ),
        "cyberpsychosis_proficiency" => (
            r#"<rect x="4" y="8" width="16" height="8" rx="3"/><line x1="9" y1="12" x2="15" y2="12"/><line x1="4" y1="12" x2="2" y2="12"/><line x1="20" y1="12" x2="22" y2="12"/>"#,
            "ico-sim",
        ),
        "simcluster_centrality" => (
            r#"<circle cx="12" cy="12" r="3"/><circle cx="12" cy="4" r="1.5"/><circle cx="19" cy="16" r="1.5"/><circle cx="5" cy="16" r="1.5"/><line x1="12" y1="5.5" x2="12" y2="9"/><line x1="14.6" y1="13.5" x2="17.7" y2="15.2"/><line x1="9.4" y1="13.5" x2="6.3" y2="15.2"/>"#,
            "ico-sim",
        ),
        "copium_reserves" => (
            r#"<rect x="7" y="6" width="10" height="15" rx="3"/><path d="M9 6V3h6v3"/><line x1="7" y1="13" x2="17" y2="13"/>"#,
            "ico-sim",
        ),
        "gwernian_archival_recall" => (
            r#"<path d="M5 3h14v18l-7-4-7 4V3Z"/>"#,
            "ico-sim",
        ),
        "microblog_graph_curation" => (
            r#"<polygon points="3 4 21 4 14 13 14 20 10 18 10 13 3 4"/>"#,
            "ico-sim",
        ),
        "group_house_density" => (
            r#"<path d="M3 11L12 3l9 8v10H3V11Z"/><rect x="9" y="14" width="6" height="7"/>"#,
            "ico-sim",
        ),
        "acausal_trade_volume" => (
            r#"<path d="M18.2 8.2a4 4 0 1 1 0 7.6C15 15.8 9 8.2 5.8 8.2a4 4 0 1 0 0 7.6C9 15.8 15 8.2 18.2 8.2Z"/>"#,
            "ico-sim",
        ),
        "e_tsundoku_backlog" => (
            r#"<polygon points="12 3 3 8 12 13 21 8 12 3"/><polyline points="3 13 12 18 21 13"/><polyline points="3 17 12 22 21 17"/>"#,
            "ico-sim",
        ),
        "slop_resistance" => (
            r#"<path d="M12 2l2.2 6.8L21 11l-6.8 2.2L12 20l-2.2-6.8L3 11l6.8-2.2L12 2Z"/>"#,
            "ico-sim",
        ),
        "unforeseen_partying" => (
            r#"<path d="M4 20l6-14 8 8-14 6Z"/><circle cx="17" cy="5" r="1"/><circle cx="20" cy="9" r="1"/><circle cx="13" cy="3" r="1"/>"#,
            "ico-sim",
        ),
        "base_model_mysticism" => (
            r#"<path d="M6 12C6 7 9 4 12 4s6 3 6 8c1 4-2 6-3 4-1 3-3 3-3 1 0 2-2 2-3-1-1 2-4 0-3-4Z"/><circle cx="10" cy="10" r="1"/><circle cx="14" cy="10" r="1"/>"#,
            "ico-sim",
        ),
        "topos_abstraction" => (
            r#"<polygon points="12 2 21 7 21 17 12 22 3 17 3 7 12 2"/><polygon points="12 7 16.5 9.5 16.5 14.5 12 17 7.5 14.5 7.5 9.5 12 7"/>"#,
            "ico-sim",
        ),
        "paperclip_optimization" => (
            r#"<path d="M17 7v9a5 5 0 0 1-10 0V6a3.5 3.5 0 0 1 7 0v9a2 2 0 0 1-4 0V8"/>"#,
            "ico-sim",
        ),
        "tailnet_intimacy" => (
            r#"<circle cx="6" cy="6" r="2"/><circle cx="18" cy="6" r="2"/><circle cx="6" cy="18" r="2"/><circle cx="18" cy="18" r="2"/><line x1="8" y1="6" x2="16" y2="6"/><line x1="6" y1="8" x2="6" y2="16"/><line x1="18" y1="8" x2="18" y2="16"/><line x1="8" y1="18" x2="16" y2="18"/><line x1="7.5" y1="7.5" x2="16.5" y2="16.5"/>"#,
            "ico-sim",
        ),
        "ancestor_sim_belief" => (
            r#"<rect x="3" y="3" width="18" height="18" rx="1"/><rect x="7" y="7" width="10" height="10"/><rect x="10.5" y="10.5" width="3" height="3"/>"#,
            "ico-sim",
        ),
        "nothing_ever_happens_index" => (
            r#"<line x1="3" y1="12" x2="21" y2="12"/><circle cx="12" cy="12" r="2"/>"#,
            "ico-sim",
        ),
        _ => (r#"<circle cx="12" cy="12" r="7"/>"#, "ico-freedom"),
    };
    svg_wrap(inner, cls)
}

/// Crisp 16x16 SVG icon for National Policy badges.
pub fn policy_icon(icon_key: &str) -> String {
    let inner = match icon_key {
        "ballot" => r#"<rect x="4" y="10" width="16" height="11" rx="1"/><path d="M8 10V6l4-3 4 3v4"/>"#,
        "crown" => r#"<path d="M3 18h18l-2-10-4.5 4L12 5l-2.5 7L5 8 3 18Z"/>"#,
        "freedom" | "scales" => r#"<line x1="12" y1="3" x2="12" y2="21"/><path d="M5 7h14"/><path d="M3 14l2-7 2 7a2.5 2.5 0 0 1-4 0Z"/><path d="M17 14l2-7 2 7a2.5 2.5 0 0 1-4 0Z"/>"#,
        "sun" => r#"<circle cx="12" cy="12" r="4"/><line x1="12" y1="2" x2="12" y2="5"/><line x1="12" y1="19" x2="12" y2="22"/><line x1="2" y1="12" x2="5" y2="12"/><line x1="19" y1="12" x2="22" y2="12"/>"#,
        "shield" => r#"<path d="M12 2L4 5v6c0 5 3.4 9.5 8 11 4.6-1.5 8-6 8-11V5l-8-3Z"/>"#,
        "leaf" => r#"<path d="M19 4C11 4 5 10 5 18c8 0 14-6 14-14Z"/><line x1="5" y1="19" x2="14" y2="10"/>"#,
        "flame" => r#"<path d="M12 2c2 4 6 6 6 11a6 6 0 0 1-12 0c0-2.5 1.2-4.6 2.5-6.5.5 2 2 2.5 2 2.5S10 5 12 2Z"/>"#,
        "heart" => r#"<path d="M12 21S4 15.2 4 9.5A4.5 4.5 0 0 1 12 6.7 4.5 4.5 0 0 1 20 9.5C20 15.2 12 21 12 21Z"/>"#,
        "dna" => r#"<path d="M6 3c0 6 12 6 12 12 0 2-1 4-2 6"/><path d="M18 3c0 6-12 6-12 12 0 2 1 4 2 6"/>"#,
        "sword" => r#"<path d="M14.5 17.5L3 6V3h3l11.5 11.5"/><path d="M13 19l6-6"/>"#,
        "dove" => r#"<circle cx="12" cy="12" r="9"/><line x1="12" y1="3" x2="12" y2="21"/><line x1="12" y1="12" x2="6" y2="18"/><line x1="12" y1="12" x2="18" y2="18"/>"#,
        "medical" => r#"<rect x="3" y="3" width="18" height="18" rx="3"/><line x1="12" y1="7" x2="12" y2="17"/><line x1="7" y1="12" x2="17" y2="12"/>"#,
        "coin" | "coins" => r#"<circle cx="12" cy="12" r="9"/><line x1="12" y1="6" x2="12" y2="18"/>"#,
        "book" => r#"<path d="M4 5h6a3 3 0 0 1 3 3v12H4V5Z"/><path d="M20 5h-6a3 3 0 0 0-3 3v12h9V5Z"/>"#,
        "lock" => r#"<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>"#,
        "unlock" => r#"<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 7-2.5"/>"#,
        "flask" => r#"<path d="M9 3h6"/><path d="M10 3v5l-5 9a2 2 0 0 0 1.7 3h10.6a2 2 0 0 0 1.7-3l-5-9V3"/>"#,
        "gavel" => r#"<path d="M14 5l5 5-3 3-5-5 3-3Z"/><line x1="12" y1="11" x2="4" y2="19"/>"#,
        "train" => r#"<rect x="5" y="3" width="14" height="14" rx="2"/><line x1="5" y1="11" x2="19" y2="11"/>"#,
        "car" => r#"<path d="M4 15l2-6h12l2 6v4H4v-4Z"/><circle cx="7.5" cy="19" r="2"/><circle cx="16.5" cy="19" r="2"/>"#,
        "globe" => r#"<circle cx="12" cy="12" r="9"/><ellipse cx="12" cy="12" rx="4" ry="9"/><line x1="3" y1="12" x2="21" y2="12"/>"#,
        "wall" => r#"<rect x="3" y="5" width="18" height="14"/><line x1="3" y1="10" x2="21" y2="10"/><line x1="3" y1="15" x2="21" y2="15"/><line x1="12" y1="5" x2="12" y2="10"/>"#,
        "eye" => r#"<path d="M2 12s4-7 10-7 10 7 10 7-4 7-10 7-10-7-10-7Z"/><circle cx="12" cy="12" r="3"/>"#,
        "key" | "shield_key" => r#"<circle cx="8" cy="12" r="4"/><path d="M12 12h9"/><path d="M18 12v3"/>"#,
        "temple" => r#"<polygon points="12 3 2 9 22 9 12 3"/><line x1="6" y1="9" x2="6" y2="19"/><line x1="12" y1="9" x2="12" y2="19"/><line x1="18" y1="9" x2="18" y2="19"/><line x1="3" y1="20" x2="21" y2="20"/>"#,
        "compass" => r#"<circle cx="12" cy="12" r="9"/><polygon points="15 9 13 13 9 15 11 11 15 9"/>"#,
        "target" => r#"<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="3"/>"#,
        "dice" => r#"<rect x="4" y="4" width="16" height="16" rx="3"/><circle cx="9" cy="9" r="1"/><circle cx="15" cy="15" r="1"/>"#,
        "ban" => r#"<circle cx="12" cy="12" r="9"/><line x1="5.6" y1="5.6" x2="18.4" y2="18.4"/>"#,
        "ship" => r#"<path d="M3 16l2 4h14l2-4H3Z"/><path d="M12 4v12"/><path d="M12 4l6 8h-6"/>"#,
        "factory" => r#"<path d="M3 20V10l5 3V10l5 3V7l8 4v9H3Z"/>"#,
        "skull" => r#"<circle cx="12" cy="10" r="6"/><rect x="9" y="16" width="6" height="4"/><circle cx="10" cy="10" r="1"/><circle cx="14" cy="10" r="1"/>"#,
        "copyright" => r#"<circle cx="12" cy="12" r="9"/><path d="M15 9.5a4 4 0 1 0 0 5"/>"#,
        "atom" => r#"<circle cx="12" cy="12" r="2"/><ellipse cx="12" cy="12" rx="9" ry="4" transform="rotate(30 12 12)"/><ellipse cx="12" cy="12" rx="9" ry="4" transform="rotate(-30 12 12)"/>"#,
        "wind" => r#"<path d="M3 9h12a2.5 2.5 0 1 0-2.5-2.5"/><path d="M3 15h15a2.5 2.5 0 1 1-2.5 2.5"/>"#,
        "gift" => r#"<rect x="3" y="8" width="18" height="13"/><line x1="12" y1="8" x2="12" y2="21"/><path d="M12 8c-2-4-6-3-6 0h6Zm0 0c2-4 6-3 6 0h-6Z"/>"#,
        "briefcase" => r#"<rect x="3" y="7" width="18" height="13" rx="2"/><path d="M8 7V5a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>"#,
        "server" => r#"<rect x="3" y="4" width="18" height="6" rx="1"/><rect x="3" y="14" width="18" height="6" rx="1"/>"#,
        "mushroom" => r#"<path d="M4 12a8 8 0 0 1 16 0H4Z"/><rect x="9" y="12" width="6" height="8" rx="1"/>"#,
        "brain" => r#"<path d="M12 4a5 5 0 0 0-5 5v3a5 5 0 0 0 10 0V9a5 5 0 0 0-5-5Z"/><line x1="12" y1="4" x2="12" y2="17"/>"#,
        "cpu" => r#"<rect x="6" y="6" width="12" height="12" rx="1"/><line x1="9" y1="2" x2="9" y2="6"/><line x1="15" y1="2" x2="15" y2="6"/>"#,
        "lambda" => r#"<path d="M6 19L12 4l6 15"/><line x1="9" y1="13" x2="15" y2="13"/>"#,
        "bolt" | "zap" => r#"<polygon points="13 2 4 14 11 14 10 22 20 10 13 10 13 2"/>"#,
        "building" | "city" => r#"<rect x="4" y="4" width="8" height="17"/><rect x="12" y="9" width="8" height="12"/>"#,
        "house" => r#"<path d="M3 11L12 3l9 8v10H3V11Z"/>"#,
        "sparkle" => r#"<path d="M12 2l2.2 6.8L21 11l-6.8 2.2L12 20l-2.2-6.8L3 11l6.8-2.2L12 2Z"/>"#,
        "scissors" => r#"<circle cx="6" cy="7" r="2.5"/><circle cx="6" cy="17" r="2.5"/><line x1="8" y1="8.5" x2="19" y2="17"/><line x1="8" y1="15.5" x2="19" y2="7"/>"#,
        "search" => r#"<circle cx="11" cy="11" r="7"/><line x1="16.5" y1="16.5" x2="21" y2="21"/>"#,
        "feather" => r#"<path d="M20 4C13 4 7 10 4 20c10-3 16-9 16-16Z"/>"#,
        "sleep" => r#"<line x1="4" y1="12" x2="20" y2="12"/>"#,
        "cube" | "tesseract" => r#"<polygon points="12 2 21 7 21 17 12 22 3 17 3 7 12 2"/><polygon points="12 7 16.5 9.5 16.5 14.5 12 17 7.5 14.5 7.5 9.5 12 7"/>"#,
        "bagel" => r#"<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="3"/>"#,
        "utensils" => r#"<line x1="7" y1="3" x2="7" y2="21"/><line x1="17" y1="3" x2="17" y2="21"/><path d="M14 3v6a3 3 0 0 0 6 0V3"/>"#,
        "network" => r#"<circle cx="6" cy="6" r="2"/><circle cx="18" cy="6" r="2"/><circle cx="6" cy="18" r="2"/><circle cx="18" cy="18" r="2"/><line x1="8" y1="6" x2="16" y2="6"/><line x1="6" y1="8" x2="6" y2="16"/>"#,
        "firewall" => r#"<rect x="3" y="4" width="18" height="16" rx="1"/><line x1="12" y1="4" x2="12" y2="20"/>"#,
        "cloud" => r#"<path d="M6 18h12a4 4 0 0 0 1-7.8A5.5 5.5 0 0 0 8.2 8.5 4 4 0 0 0 6 18Z"/>"#,
        "warning" => r#"<path d="M12 3L2 20h20L12 3Z"/><line x1="12" y1="10" x2="12" y2="14"/>"#,
        "vortex" => r#"<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="4"/>"#,
        "ruler" => r#"<rect x="3" y="8" width="18" height="8"/><line x1="7" y1="8" x2="7" y2="12"/><line x1="12" y1="8" x2="12" y2="13"/><line x1="17" y1="8" x2="17" y2="12"/>"#,
        "chart" => r#"<polyline points="3 18 8 12 13 15 21 5"/>"#,
        "megaphone" => r#"<path d="M3 11v3l12 4V7L3 11Z"/><path d="M15 9l5-2v10l-5-2"/>"#,
        "prism" => r#"<polygon points="12 3 3 19 21 19 12 3"/>"#,
        "flag_warn" => r#"<line x1="5" y1="3" x2="5" y2="21"/><path d="M5 4h14l-3 5 3 5H5"/>"#,
        _ => r#"<circle cx="12" cy="12" r="7"/>"#,
    };
    svg_wrap(inner, "ico-policy")
}
