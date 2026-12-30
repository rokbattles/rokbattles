//! The game encodes level, reward tier and damage percentage in translated prose.

use std::sync::LazyLock;

use super::templates::BODY_TEMPLATES;

#[derive(Debug, PartialEq)]
pub(super) struct ContentParams {
    pub percentage: f64,
    pub tier: i64,
    pub level: i64,
}

#[derive(Debug, PartialEq, Eq)]
enum TemplateToken<'a> {
    Literal(&'a str),
    Placeholder(&'a str),
}

pub(super) fn extract_content_params(
    content: &str,
    sub_param: i64,
    target_name: &str,
) -> Option<ContentParams> {
    // Some localized bodies use non-breaking spaces where templates use ordinary spaces.
    let content = content.replace('\u{a0}', " ");
    static TEMPLATES: LazyLock<Vec<Vec<TemplateToken<'static>>>> = LazyLock::new(|| {
        BODY_TEMPLATES.iter().map(|template| tokenize_template(template.trim())).collect()
    });
    TEMPLATES
        .iter()
        .find_map(|tokens| match_template(tokens, content.trim(), sub_param, target_name))
}

fn match_template(
    tokens: &[TemplateToken<'_>],
    content: &str,
    sub_param: i64,
    target_name: &str,
) -> Option<ContentParams> {
    let mut remaining = content;
    let mut percentage = None;
    let mut tier = None;
    let mut level = None;

    for (index, token) in tokens.iter().enumerate() {
        match token {
            TemplateToken::Literal(literal) => {
                remaining = remaining.strip_prefix(*literal)?;
            }
            TemplateToken::Placeholder(name) => {
                // Capture up to the next literal so localized placeholder order
                // can vary without changing the field mapping below.
                let next_literal = tokens.iter().skip(index + 1).find_map(|token| match token {
                    TemplateToken::Literal(literal) if !literal.is_empty() => Some(*literal),
                    TemplateToken::Literal(_) | TemplateToken::Placeholder(_) => None,
                });
                let capture = match next_literal {
                    Some(literal) => {
                        let end = remaining.find(literal)?;
                        let (capture, rest) = remaining.split_at_checked(end)?;
                        remaining = rest;
                        capture
                    }
                    None => {
                        let capture = remaining;
                        remaining = "";
                        capture
                    }
                };

                match *name {
                    "p2" => level = parse_level(capture.trim()),
                    "p3" => percentage = parse_damage_percentage(capture.trim()),
                    "p4" => tier = capture.trim().parse::<u32>().ok().map(i64::from),
                    _ => {}
                }
            }
        }
    }

    if !remaining.trim().is_empty() {
        return None;
    }

    // Some templates supply a target name rather than a numeric level. Try its
    // digits next, then use level 11 for subParam 3 when neither source has one.
    let level =
        level.or_else(|| parse_level(target_name)).or_else(|| (sub_param == 3).then_some(11))?;

    Some(ContentParams { percentage: percentage?, tier: tier?, level })
}

fn tokenize_template(template: &str) -> Vec<TemplateToken<'_>> {
    let mut tokens = Vec::new();
    let mut remaining = template;

    while let Some((literal, after_start)) = remaining.split_once('{') {
        let Some((name, rest)) = after_start.split_once('}') else {
            // An unmatched opening brace is literal text.
            break;
        };
        if !literal.is_empty() {
            tokens.push(TemplateToken::Literal(literal));
        }
        tokens.push(TemplateToken::Placeholder(name));
        remaining = rest;
    }

    if !remaining.is_empty() {
        tokens.push(TemplateToken::Literal(remaining));
    }

    tokens
}

// Locales can put % before or after the value. Strip the marker, not the scale.
fn parse_damage_percentage(value: &str) -> Option<f64> {
    let trimmed = value.trim().trim_prefix('%').trim_start().trim_suffix('%').trim_end();
    if trimmed.contains('%') {
        return None;
    }
    let parsed = trimmed.parse::<f64>().ok()?;
    if !parsed.is_finite() {
        return None;
    }
    Some(parsed)
}

fn parse_level(value: &str) -> Option<i64> {
    let trimmed = value.trim();
    if let Ok(level) = trimmed.parse::<u32>() {
        return Some(i64::from(level));
    }

    let start = trimmed.find(|character: char| character.is_ascii_digit())?;
    let digits = trimmed.get(start..)?;
    let end = digits.find(|character: char| !character.is_ascii_digit()).unwrap_or(digits.len());
    digits.get(..end)?.parse::<i64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localized_template_matcher_extracts_content_params() {
        let content = "执政官！位于X:582 Y:629的等级7野蛮人城寨在您的猛攻之下已经被摧毁，您在这次战役中总共造成了52%的伤害，因此获得了<color=#00980e>6阶</color>的战利品：";

        let params = extract_content_params(content, 1, "Level7").expect("params");

        assert_eq!(params, ContentParams { percentage: 52.0, tier: 6, level: 7 });
    }

    #[test]
    fn localized_template_matcher_extracts_turkish_prefix_percentage() {
        let content = "Tebrikler! X:580 Y:552 konumundaki 7. Seviye barbar kalesi şiddetli saldırın sayesinde yok edildi.\n\nToplam hasarın %16 kısmını verdiğin için aşağıdaki <color=#00980e>Katman 3</color> ödüllerini aldın:";

        let params = extract_content_params(content, 1, "Seviye7").expect("params");

        assert_eq!(params, ContentParams { percentage: 16.0, tier: 3, level: 7 });
    }

    #[test]
    fn localized_template_matcher_defaults_marauder_level() {
        let content = "Congratulations! The Marauder Encampment at X:1172 Y:208 has been destroyed by your mighty onslaught. You dealt 15% of the total damage and as a result have received the following <color=#00980e>Tier 3</color> trophies:";

        let params = extract_content_params(content, 3, "Marauder Encampment").expect("params");

        assert_eq!(params, ContentParams { percentage: 15.0, tier: 3, level: 11 });
    }
}
