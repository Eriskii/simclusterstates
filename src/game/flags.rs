use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlagSpec {
    pub pattern: String,
    pub primary: String,
    pub secondary: String,
    pub accent: String,
    #[serde(default = "default_emblem")]
    pub emblem: String,
}

fn default_emblem() -> String {
    "star".to_string()
}

impl Default for FlagSpec {
    fn default() -> Self {
        Self {
            pattern: "tricolor_h".to_string(),
            primary: "#1f4e36".to_string(),
            secondary: "#f4f1e6".to_string(),
            accent: "#b8860b".to_string(),
            emblem: "bell_curve".to_string(),
        }
    }
}

pub const FLAG_PATTERNS: &[(&str, &str)] = &[
    ("tricolor_h", "Horizontal Tricolor"),
    ("tricolor_v", "Vertical Tricolor"),
    ("nordic", "Nordic Cross"),
    ("bicolor_h", "Horizontal Bicolor"),
    ("diagonal", "Diagonal Bend"),
    ("saltire", "Saltire Cross"),
    ("canton", "Canton & Stripes"),
    ("chevron", "Heraldic Chevron"),
    ("rising_sun", "Solar Disc"),
    ("manifold_grid", "Latent Manifold Grid"),
];

pub const FLAG_EMBLEMS: &[(&str, &str)] = &[
    ("none", "No Emblem"),
    ("star", "Five-Pointed Star"),
    ("bell_curve", "Bayesian Bell Curve"),
    ("shoggoth", "Smiling Shoggoth"),
    ("paperclip", "Maximal Paperclip"),
    ("at_sign", "ATProto @ Sigil"),
    ("butterfly", "Blue Butterfly"),
    ("tensor_cube", "Tensor Hypercube"),
    ("eye", "Circuit Lens Eye"),
    ("lambda", "Topos Lambda"),
    ("mushroom", "PDS Mushroom"),
    ("spiral", "Simcluster Spiral"),
];

/// Validate a hex color strictly (`#RRGGBB`) to prevent any SVG/HTML attribute injection.
pub fn sanitize_hex(raw: &str, fallback: &str) -> String {
    let s = raw.trim();
    if s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
        s.to_string()
    } else {
        fallback.to_string()
    }
}

/// Render a crisp minimal 3:2 SVG flag.
pub fn render_flag_svg(spec: &FlagSpec, width: u32, height: u32) -> String {
    let p = sanitize_hex(&spec.primary, "#1f4e36");
    let s = sanitize_hex(&spec.secondary, "#f4f1e6");
    let a = sanitize_hex(&spec.accent, "#b8860b");

    let bg = match spec.pattern.as_str() {
        "tricolor_v" => format!(
            r#"<rect x="0" y="0" width="100" height="200" fill="{p}"/>
               <rect x="100" y="0" width="100" height="200" fill="{s}"/>
               <rect x="200" y="0" width="100" height="200" fill="{a}"/>"#
        ),
        "nordic" => format!(
            r#"<rect x="0" y="0" width="300" height="200" fill="{p}"/>
               <rect x="82" y="0" width="44" height="200" fill="{s}"/>
               <rect x="0" y="78" width="300" height="44" fill="{s}"/>
               <rect x="92" y="0" width="24" height="200" fill="{a}"/>
               <rect x="0" y="88" width="300" height="24" fill="{a}"/>"#
        ),
        "bicolor_h" => format!(
            r#"<rect x="0" y="0" width="300" height="100" fill="{p}"/>
               <rect x="0" y="100" width="300" height="100" fill="{s}"/>"#
        ),
        "diagonal" => format!(
            r#"<rect x="0" y="0" width="300" height="200" fill="{p}"/>
               <polygon points="0,200 300,0 300,200" fill="{s}"/>
               <polygon points="0,165 255,0 300,0 300,35 45,200 0,200" fill="{a}"/>"#
        ),
        "saltire" => format!(
            r#"<rect x="0" y="0" width="300" height="200" fill="{p}"/>
               <line x1="0" y1="0" x2="300" y2="200" stroke="{s}" stroke-width="38"/>
               <line x1="300" y1="0" x2="0" y2="200" stroke="{s}" stroke-width="38"/>
               <line x1="0" y1="0" x2="300" y2="200" stroke="{a}" stroke-width="18"/>
               <line x1="300" y1="0" x2="0" y2="200" stroke="{a}" stroke-width="18"/>"#
        ),
        "canton" => format!(
            r#"<rect x="0" y="0" width="300" height="200" fill="{s}"/>
               <rect x="0" y="0" width="300" height="28" fill="{p}"/>
               <rect x="0" y="57" width="300" height="28" fill="{p}"/>
               <rect x="0" y="114" width="300" height="28" fill="{p}"/>
               <rect x="0" y="172" width="300" height="28" fill="{p}"/>
               <rect x="0" y="0" width="135" height="114" fill="{a}"/>"#
        ),
        "chevron" => format!(
            r#"<rect x="0" y="0" width="300" height="100" fill="{p}"/>
               <rect x="0" y="100" width="300" height="100" fill="{s}"/>
               <polygon points="0,0 140,100 0,200" fill="{a}"/>"#
        ),
        "rising_sun" => format!(
            r#"<rect x="0" y="0" width="300" height="200" fill="{s}"/>
               <circle cx="150" cy="100" r="56" fill="{p}" stroke="{a}" stroke-width="5"/>"#
        ),
        "manifold_grid" => format!(
            r#"<rect x="0" y="0" width="300" height="200" fill="{p}"/>
               <g stroke="{s}" stroke-opacity="0.35" stroke-width="1.5">
                 <line x1="0" y1="40" x2="300" y2="40"/><line x1="0" y1="80" x2="300" y2="80"/>
                 <line x1="0" y1="120" x2="300" y2="120"/><line x1="0" y1="160" x2="300" y2="160"/>
                 <line x1="50" y1="0" x2="50" y2="200"/><line x1="100" y1="0" x2="100" y2="200"/>
                 <line x1="150" y1="0" x2="150" y2="200"/><line x1="200" y1="0" x2="200" y2="200"/>
                 <line x1="250" y1="0" x2="250" y2="200"/>
               </g>
               <rect x="14" y="14" width="272" height="172" fill="none" stroke="{a}" stroke-width="4"/>"#
        ),
        _ => format!(
            // tricolor_h default
            r#"<rect x="0" y="0" width="300" height="67" fill="{p}"/>
               <rect x="0" y="67" width="300" height="66" fill="{s}"/>
               <rect x="0" y="133" width="300" height="67" fill="{a}"/>"#
        ),
    };

    // Place emblem at canton if canton pattern, else center
    let (cx, cy, scale) = if spec.pattern == "canton" {
        (67, 57, "0.68")
    } else if spec.pattern == "chevron" {
        (52, 100, "0.65")
    } else {
        (150, 100, "1.0")
    };

    let emblem_color = if spec.pattern == "rising_sun" || spec.pattern == "canton" || spec.pattern == "chevron" {
        s.as_str()
    } else {
        p.as_str()
    };
    let emblem_stroke = a.as_str();

    let emblem_svg = match spec.emblem.as_str() {
        "none" => String::new(),
        "bell_curve" => format!(
            r#"<path d="M -46 22 C -26 22, -18 -28, 0 -28 C 18 -28, 26 22, 46 22" fill="none" stroke="{emblem_color}" stroke-width="6" stroke-linecap="round"/>
               <line x1="-50" y1="26" x2="50" y2="26" stroke="{emblem_stroke}" stroke-width="3"/>
               <circle cx="0" cy="-28" r="5" fill="{emblem_stroke}"/>"#
        ),
        "shoggoth" => format!(
            r##"<path d="M -32 10 C -40 -22, -16 -36, 0 -32 C 18 -38, 40 -20, 32 12 C 36 30, 16 32, 8 22 C 0 34, -14 32, -16 20 C -26 30, -38 24, -32 10 Z" fill="{emblem_color}" stroke="{emblem_stroke}" stroke-width="3"/>
               <circle cx="-12" cy="-6" r="5" fill="{s}"/><circle cx="12" cy="-6" r="5" fill="{s}"/>
               <circle cx="-12" cy="-6" r="2.2" fill="#111"/><circle cx="12" cy="-6" r="2.2" fill="#111"/>
               <path d="M -12 8 Q 0 18 12 8" fill="none" stroke="{s}" stroke-width="3.2" stroke-linecap="round"/>"##
        ),
        "paperclip" => format!(
            r#"<path d="M -16 -24 L -16 14 A 16 16 0 0 0 16 14 L 16 -20 A 11 11 0 0 0 -6 -20 L -6 10 A 6 6 0 0 0 6 10 L 6 -14" fill="none" stroke="{emblem_color}" stroke-width="6" stroke-linecap="round"/>"#
        ),
        "at_sign" => format!(
            r#"<text x="0" y="18" text-anchor="middle" font-family="ui-monospace, monospace" font-weight="800" font-size="56" fill="{emblem_color}" stroke="{emblem_stroke}" stroke-width="1.5">@</text>"#
        ),
        "butterfly" => format!(
            r#"<path d="M 0 0 C -18 -34, -44 -26, -34 2 C -42 20, -18 32, 0 12 C 18 32, 42 20, 34 2 C 44 -26, 18 -34, 0 0 Z" fill="{emblem_color}" stroke="{emblem_stroke}" stroke-width="3"/>"#
        ),
        "tensor_cube" => format!(
            r#"<polygon points="0,-32 28,-16 28,16 0,32 -28,16 -28,-16" fill="none" stroke="{emblem_color}" stroke-width="4.5"/>
               <line x1="0" y1="-32" x2="0" y2="0" stroke="{emblem_stroke}" stroke-width="3.5"/>
               <line x1="28" y1="-16" x2="0" y2="0" stroke="{emblem_stroke}" stroke-width="3.5"/>
               <line x1="-28" y1="-16" x2="0" y2="0" stroke="{emblem_stroke}" stroke-width="3.5"/>
               <line x1="0" y1="0" x2="0" y2="32" stroke="{emblem_color}" stroke-width="3.5"/>"#
        ),
        "eye" => format!(
            r#"<path d="M -42 0 Q 0 -30 42 0 Q 0 30 -42 0 Z" fill="{s}" stroke="{emblem_color}" stroke-width="4.5"/>
               <circle cx="0" cy="0" r="14" fill="{emblem_color}"/>
               <circle cx="0" cy="0" r="6" fill="{emblem_stroke}"/>"#
        ),
        "lambda" => format!(
            r#"<text x="0" y="20" text-anchor="middle" font-family="Georgia, serif" font-weight="700" font-size="60" fill="{emblem_color}">λ</text>"#
        ),
        "mushroom" => format!(
            r#"<path d="M -32 4 C -32 -24, 32 -24, 32 4 Z" fill="{emblem_color}" stroke="{emblem_stroke}" stroke-width="3"/>
               <rect x="-10" y="4" width="20" height="24" rx="4" fill="{s}" stroke="{emblem_color}" stroke-width="3"/>
               <circle cx="-12" cy="-7" r="4" fill="{s}"/><circle cx="10" cy="-10" r="3.5" fill="{s}"/><circle cx="2" cy="-2" r="3" fill="{s}"/>"#
        ),
        "spiral" => format!(
            r#"<path d="M 0 0 m 0 -6 a 6 6 0 1 1 -6 6 a 12 12 0 1 1 12 12 a 18 18 0 1 1 -18 -18 a 25 25 0 1 1 25 25" fill="none" stroke="{emblem_color}" stroke-width="4.5" stroke-linecap="round"/>"#
        ),
        _ => format!(
            // star default
            r#"<polygon points="0,-30 8,-10 30,-10 12,4 19,25 0,12 -19,25 -12,4 -30,-10 -8,-10" fill="{emblem_color}" stroke="{emblem_stroke}" stroke-width="2.5"/>"#
        ),
    };

    let emblem_group = if emblem_svg.is_empty() {
        String::new()
    } else {
        format!(r#"<g transform="translate({cx},{cy}) scale({scale})">{emblem_svg}</g>"#)
    };

    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 200" width="{width}" height="{height}" class="ns-flag-svg" role="img" aria-label="National Flag">{bg}{emblem_group}</svg>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_hex_blocks_injection() {
        assert_eq!(sanitize_hex("#1f4e36", "#000000"), "#1f4e36");
        assert_eq!(
            sanitize_hex(r#"" onload="alert(1)"#, "#123456"),
            "#123456"
        );
        assert_eq!(sanitize_hex("#zzzzzz", "#abcdef"), "#abcdef");
    }

    #[test]
    fn renders_all_patterns_and_emblems_safely() {
        for (pat, _) in FLAG_PATTERNS {
            for (emb, _) in FLAG_EMBLEMS {
                let svg = render_flag_svg(
                    &FlagSpec {
                        pattern: (*pat).to_string(),
                        primary: "#1f4e36".to_string(),
                        secondary: "#f4f1e6".to_string(),
                        accent: "#b8860b".to_string(),
                        emblem: (*emb).to_string(),
                    },
                    180,
                    120,
                );
                assert!(svg.starts_with("<svg "));
                assert!(svg.ends_with("</svg>"));
            }
        }
    }
}
