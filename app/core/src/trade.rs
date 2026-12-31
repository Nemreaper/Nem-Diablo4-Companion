//! Two-layer Cloudflare-safe `diablo.trade` Deep-Link builder, strict 3-path
//! host validation, offline browser-URL template calibration, and 1-click copy chips.
//!
//! Zero HTTP dependencies: constructs deterministic percent-encoded URLs completely offline.

use std::collections::HashSet;

use thiserror::Error;
use url::{Host, Url};

use crate::model::{
    ClassId, DIABLO_TRADE_BASE_URL, GearSlotId, ItemRarity, PaperDollSlotId, TalismanSlotId,
    TargetItem, TradeFilterTemplate, TradeMode, TradeRealm, TradeSettings,
};

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TradeTemplateError {
    #[error("invalid diablo.trade URL: {0}")]
    InvalidUrl(String),
    #[error("disallowed diablo.trade base URL: {0}")]
    DisallowedBaseUrl(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltTradeLink {
    pub url: String,
    pub layer2_affix_count: usize,
    pub unmapped_affixes: Vec<String>,
    pub copy_chips: Vec<String>,
}

fn raw_authority_has_explicit_port(trimmed: &str) -> bool {
    let Some(after_scheme) = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("HTTPS://"))
    else {
        return false;
    };
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let host_part = authority
        .rsplit_once('@')
        .map_or(authority, |(_, right)| right);
    host_part.contains(':')
}

/// Validates that `raw` uses `https`, exact host `diablo.trade` (case-insensitive),
/// no userinfo, and no custom/explicit port (`B11`).
pub fn validate_diablo_trade_base_url(raw: &str) -> Result<Url, TradeTemplateError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return Err(TradeTemplateError::InvalidUrl(
            "empty or contains control characters".into(),
        ));
    }

    let url = Url::parse(trimmed).map_err(|e| TradeTemplateError::InvalidUrl(e.to_string()))?;
    if url.scheme() != "https" {
        return Err(TradeTemplateError::DisallowedBaseUrl(format!(
            "HTTPS required (got '{}')",
            url.scheme()
        )));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(TradeTemplateError::DisallowedBaseUrl(
            "userinfo is forbidden in diablo.trade URLs".into(),
        ));
    }
    if url.port().is_some() || raw_authority_has_explicit_port(trimmed) {
        return Err(TradeTemplateError::DisallowedBaseUrl(
            "custom ports are forbidden in diablo.trade URLs".into(),
        ));
    }
    match url.host() {
        Some(Host::Domain(domain)) if domain.eq_ignore_ascii_case("diablo.trade") => Ok(url),
        Some(Host::Domain(domain)) => Err(TradeTemplateError::DisallowedBaseUrl(format!(
            "host '{domain}' is not exact host 'diablo.trade'"
        ))),
        Some(Host::Ipv4(_) | Host::Ipv6(_)) => Err(TradeTemplateError::DisallowedBaseUrl(
            "IP literal hosts are forbidden".into(),
        )),
        None => Err(TradeTemplateError::DisallowedBaseUrl("missing host".into())),
    }
}

fn mode_key_and_default(realm: TradeRealm, mode: TradeMode) -> (&'static str, &'static str) {
    match (realm, mode) {
        (TradeRealm::Seasonal, TradeMode::Softcore) => ("seasonal_softcore", "season softcore"),
        (TradeRealm::Seasonal, TradeMode::Hardcore) => ("seasonal_hardcore", "season hardcore"),
        (TradeRealm::Eternal, TradeMode::Softcore) => ("eternal_softcore", "eternal softcore"),
        (TradeRealm::Eternal, TradeMode::Hardcore) => ("eternal_hardcore", "eternal hardcore"),
    }
}

fn fallback_slot_value(slot: PaperDollSlotId, class: ClassId) -> &'static str {
    match slot {
        PaperDollSlotId::Gear(GearSlotId::Helm) => "helm",
        PaperDollSlotId::Gear(GearSlotId::Chest) => "chest armor",
        PaperDollSlotId::Gear(GearSlotId::Gloves) => "gloves",
        PaperDollSlotId::Gear(GearSlotId::Pants) => "pants",
        PaperDollSlotId::Gear(GearSlotId::Boots) => "boots",
        PaperDollSlotId::Gear(GearSlotId::Amulet) => "amulet",
        PaperDollSlotId::Gear(GearSlotId::Ring1 | GearSlotId::Ring2) => "ring",
        PaperDollSlotId::Gear(GearSlotId::MainHand) => match class {
            ClassId::Spiritborn => "glaive",
            _ => "weapon",
        },
        PaperDollSlotId::Gear(GearSlotId::OffHand) => "offhand",
        PaperDollSlotId::Gear(GearSlotId::TwoHandBludgeoning | GearSlotId::TwoHandSlashing) => {
            "two-handed"
        }
        PaperDollSlotId::Gear(GearSlotId::Ranged) => "ranged",
        PaperDollSlotId::Gear(GearSlotId::DualWieldMain | GearSlotId::DualWieldOff) => "one-handed",
        PaperDollSlotId::Talisman(TalismanSlotId::HoradricSeal) => "horadric seal",
        PaperDollSlotId::Talisman(_) => "charm",
    }
}

/// Normalizes affix/item labels for 1-click `diablo.trade` copy chips so
/// unresolved template placeholders (`{value1}`, `{value2}`, `{if:...}`,
/// `[Affix_Value...]`, stray `X `) or dangling leading operators (`+ to `, `+ `, `x `)
/// never leak into copy chips.
pub fn normalize_copy_chip_text(raw: &str) -> String {
    let sanitized = crate::catalog::sanitize_d4_display_text(raw);
    let mut collapsed = sanitized.split_whitespace().collect::<Vec<_>>().join(" ");
    loop {
        let trimmed = collapsed.trim();
        let next = if let Some(rest) = trimmed.strip_prefix("+ X ") {
            rest
        } else if let Some(rest) = trimmed.strip_prefix("- X ") {
            rest
        } else if let Some(rest) = trimmed.strip_prefix("X ") {
            rest
        } else if let Some(rest) = trimmed.strip_prefix("+ to ") {
            rest
        } else if let Some(rest) = trimmed.strip_prefix("+ ") {
            if rest.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                break;
            }
            rest
        } else if let Some(rest) = trimmed.strip_prefix("- ") {
            if rest.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                break;
            }
            rest
        } else if let Some(rest) = trimmed.strip_prefix("x ") {
            rest
        } else if let Some(rest) = trimmed.strip_prefix("to ") {
            rest
        } else {
            break;
        };
        collapsed = next.trim().to_string();
    }

    let final_str = collapsed.trim();
    if matches!(final_str, "" | "+" | "-" | "x" | "X" | "to" | "+ to") {
        String::new()
    } else {
        final_str.to_string()
    }
}

fn push_unique_chip(chips: &mut Vec<String>, seen: &mut HashSet<String>, raw: &str) {
    let normalized = normalize_copy_chip_text(raw);
    if normalized.is_empty() {
        return;
    }
    let key = normalized.to_ascii_lowercase();
    if seen.insert(key) {
        chips.push(normalized);
    }
}

/// Builds a deterministic percent-encoded `diablo.trade` deep-link completely offline.
///
/// Layer 1 emits verified base URL + realm/mode + slot/category + Unique/Mythic name.
/// Layer 2 emits mapped `affix_key_overrides` and surfaces unmapped affixes + top search
/// terms as 1-click `copy_chips`. Hostile/invalid `template.base_url` values loaded from
/// disk fall back defensively to [`DIABLO_TRADE_BASE_URL`].
pub fn build_trade_deep_link(
    item: &TargetItem,
    class: ClassId,
    settings: &TradeSettings,
) -> BuiltTradeLink {
    let template = &settings.template;
    let mut url = validate_diablo_trade_base_url(&template.base_url)
        .unwrap_or_else(|_| Url::parse(DIABLO_TRADE_BASE_URL).expect("canonical URL is valid"));
    url.set_query(None);
    url.set_fragment(None);

    let (mode_key, default_mode_val) = mode_key_and_default(settings.realm, settings.mode);
    let mode_val = template
        .mode_values
        .get(mode_key)
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(default_mode_val);

    let slot_val = match item.slot {
        PaperDollSlotId::Gear(g) => template
            .slot_values
            .get(&g)
            .map(String::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| fallback_slot_value(item.slot, class)),
        PaperDollSlotId::Talisman(_) => fallback_slot_value(item.slot, class),
    };

    let mut layer2_affix_count = 0usize;
    let mut unmapped_affixes = Vec::new();
    let mut copy_chips = Vec::new();
    let mut seen_chips = HashSet::new();

    {
        let mut pairs = url.query_pairs_mut();

        let param_mode = template.param_mode.trim();
        if !param_mode.is_empty() {
            pairs.append_pair(param_mode, mode_val);
        }

        let param_slot = template.param_slot.trim();
        if !param_slot.is_empty() {
            pairs.append_pair(param_slot, slot_val);
        }

        let param_item = template.param_item.trim();
        if matches!(item.rarity, ItemRarity::Unique | ItemRarity::Mythic)
            && !item.display_name.trim().is_empty()
            && !param_item.is_empty()
        {
            pairs.append_pair(param_item, item.display_name.trim());
        }

        let param_affix = template.param_affix.trim();
        for affix in item.explicits.iter().chain(item.tempered.iter()) {
            if let Some(nid) = affix.nid
                && let Some(mapped_key) = template.affix_key_overrides.get(&nid)
                && !mapped_key.trim().is_empty()
                && !param_affix.is_empty()
            {
                pairs.append_pair(param_affix, mapped_key.trim());
                layer2_affix_count += 1;
            } else if !affix.display_text.trim().is_empty() {
                unmapped_affixes.push(affix.display_text.trim().to_string());
            }
        }
    }

    if matches!(item.rarity, ItemRarity::Unique | ItemRarity::Mythic) {
        push_unique_chip(&mut copy_chips, &mut seen_chips, &item.display_name);
    }
    if let Some(aspect) = &item.aspect {
        push_unique_chip(&mut copy_chips, &mut seen_chips, &aspect.display_name);
    }
    for affix in item.explicits.iter().filter(|a| a.is_greater_affix) {
        push_unique_chip(&mut copy_chips, &mut seen_chips, &affix.display_text);
    }
    for affix in item.explicits.iter().filter(|a| !a.is_greater_affix) {
        push_unique_chip(&mut copy_chips, &mut seen_chips, &affix.display_text);
    }
    for temper in &item.tempered {
        push_unique_chip(&mut copy_chips, &mut seen_chips, &temper.display_text);
    }
    if let Some(horadric) = &item.horadric_affix {
        push_unique_chip(&mut copy_chips, &mut seen_chips, &horadric.display_text);
    }

    BuiltTradeLink {
        url: url.into(),
        layer2_affix_count,
        unmapped_affixes,
        copy_chips,
    }
}

/// Parses a user-pasted browser-copied `https://diablo.trade/...` URL completely offline
/// to calibrate base URL and query parameter keys in [`TradeFilterTemplate`].
pub fn calibrate_template_from_browser_url(
    current: &TradeFilterTemplate,
    pasted_url: &str,
) -> Result<TradeFilterTemplate, TradeTemplateError> {
    let parsed = validate_diablo_trade_base_url(pasted_url)?;
    let mut updated = current.clone();

    let mut clean_base = parsed.clone();
    clean_base.set_query(None);
    clean_base.set_fragment(None);
    updated.base_url = clean_base.into();

    for (k, v) in parsed.query_pairs() {
        let key = k.trim();
        let val = v.trim();
        if key.is_empty() {
            continue;
        }
        let lower_k = key.to_ascii_lowercase();
        let lower_v = val.to_ascii_lowercase();

        if matches!(lower_k.as_str(), "mode" | "realm" | "league")
            || lower_k == current.param_mode.to_ascii_lowercase()
        {
            updated.param_mode = key.to_string();
            if !val.is_empty() {
                let is_eternal = lower_v.contains("eternal");
                let is_season = lower_v.contains("season");
                let is_hc = lower_v.contains("hardcore") || lower_v.contains("hc");
                let is_sc = lower_v.contains("softcore") || lower_v.contains("sc");
                let bucket = match (is_season, is_eternal, is_sc, is_hc) {
                    (true, false, true, false) => Some("seasonal_softcore"),
                    (true, false, false, true) => Some("seasonal_hardcore"),
                    (false, true, true, false) => Some("eternal_softcore"),
                    (false, true, false, true) => Some("eternal_hardcore"),
                    _ => None,
                };
                if let Some(mode_key) = bucket {
                    updated
                        .mode_values
                        .insert(mode_key.to_string(), val.to_string());
                }
            }
        } else if matches!(
            lower_k.as_str(),
            "equipment" | "slot" | "category" | "itemtype" | "type"
        ) || lower_k == current.param_slot.to_ascii_lowercase()
        {
            updated.param_slot = key.to_string();
        } else if matches!(lower_k.as_str(), "item" | "unique" | "name" | "itemname")
            || lower_k == current.param_item.to_ascii_lowercase()
        {
            updated.param_item = key.to_string();
        } else if matches!(
            lower_k.as_str(),
            "affix" | "affixes" | "stat" | "stats" | "filter"
        ) || lower_k == current.param_affix.to_ascii_lowercase()
        {
            updated.param_affix = key.to_string();
        }
    }

    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{TargetAffix, TargetAspect};
    use std::collections::BTreeMap;

    #[test]
    fn validate_diablo_trade_base_url_enforces_https_exact_host_no_userinfo_no_port() {
        let ok = validate_diablo_trade_base_url("https://diablo.trade/listings/items")
            .expect("canonical URL valid");
        assert_eq!(ok.scheme(), "https");
        assert_eq!(ok.host_str(), Some("diablo.trade"));

        let ok_upper =
            validate_diablo_trade_base_url("  https://DIABLO.TRADE/listings/items?mode=season  ")
                .expect("case-insensitive host valid");
        assert_eq!(ok_upper.host_str(), Some("diablo.trade"));

        let rejected = [
            "",
            "   ",
            "http://diablo.trade/listings/items",
            "https://sub.diablo.trade/listings/items",
            "https://evil-diablo.trade/listings/items",
            "https://diablo.trade.evil.com/listings/items",
            "https://user@diablo.trade/listings/items",
            "https://user:pass@diablo.trade/listings/items",
            "https://diablo.trade:443/listings/items",
            "https://diablo.trade:8443/listings/items",
            "https://127.0.0.1/listings/items",
            "https://[::1]/listings/items",
            "javascript:alert(1)",
            "https://diablo.trade/listings/items\nX-Inject: 1",
        ];
        for bad in rejected {
            assert!(
                validate_diablo_trade_base_url(bad).is_err(),
                "expected hostile URL to be rejected: {bad:?}"
            );
        }
    }

    #[test]
    fn build_trade_deep_link_covers_all_eight_classes_layer1_layer2_encoding_and_copy_chips() {
        let mut settings = TradeSettings {
            realm: TradeRealm::Seasonal,
            mode: TradeMode::Hardcore,
            template: TradeFilterTemplate::default(),
        };
        settings
            .template
            .affix_key_overrides
            .insert(101, "attack_speed".into());

        // Test every class's weapon slots produce valid percent-encoded URLs.
        for class in ClassId::ALL {
            for &slot in class.gear_slots() {
                let item = TargetItem {
                    slot: PaperDollSlotId::Gear(slot),
                    item_id: format!("Item_{slot:?}"),
                    display_name: "Ramaladni's Magnum Opus & +15% Crit".into(),
                    base_type: "Sword".into(),
                    rarity: ItemRarity::Unique,
                    explicits: vec![
                        TargetAffix {
                            nid: Some(101),
                            display_text: "+15% Attack Speed & Crit".into(),
                            is_greater_affix: true,
                            ..TargetAffix::default()
                        },
                        TargetAffix {
                            nid: Some(202),
                            display_text: "+420 Maximum Life".into(),
                            is_greater_affix: false,
                            ..TargetAffix::default()
                        },
                    ],
                    ..TargetItem::default()
                };

                let built = build_trade_deep_link(&item, class, &settings);
                let parsed = Url::parse(&built.url).expect("valid deep-link URL");
                assert_eq!(parsed.scheme(), "https");
                assert_eq!(parsed.host_str(), Some("diablo.trade"));

                let params: BTreeMap<String, String> = parsed
                    .query_pairs()
                    .map(|(k, v)| (k.into_owned(), v.into_owned()))
                    .collect();
                assert_eq!(
                    params.get("mode").map(String::as_str),
                    Some("season hardcore")
                );
                assert!(params.contains_key("equipment"));
                assert_eq!(
                    params.get("item").map(String::as_str),
                    Some("Ramaladni's Magnum Opus & +15% Crit")
                );
                assert_eq!(
                    params.get("affix").map(String::as_str),
                    Some("attack_speed")
                );
                assert_eq!(built.layer2_affix_count, 1);
                assert_eq!(built.unmapped_affixes, vec!["+420 Maximum Life"]);
                assert!(
                    built
                        .copy_chips
                        .contains(&"Ramaladni's Magnum Opus & +15% Crit".to_string())
                );
                assert!(
                    built
                        .copy_chips
                        .contains(&"+15% Attack Speed & Crit".to_string())
                );
                assert!(built.copy_chips.contains(&"+420 Maximum Life".to_string()));
                // Raw unescaped `&` inside value must be percent-encoded (`%26`).
                assert!(built.url.contains("%26"));
            }
        }

        // Legendary item omits `item=` filter, falls back cleanly to Layer 1 with 0 overrides,
        // and includes Aspect + Greater Affix copy chips.
        let default_settings = TradeSettings::default();
        let leg = TargetItem {
            slot: PaperDollSlotId::Gear(GearSlotId::Gloves),
            display_name: "Ancestral Gloves".into(),
            rarity: ItemRarity::Legendary,
            aspect: Some(TargetAspect {
                display_name: "Aspect of the Expectant".into(),
                ..TargetAspect::default()
            }),
            explicits: vec![
                TargetAffix {
                    nid: Some(500),
                    display_text: "+3 Ranks to Blessed Hammer".into(),
                    is_greater_affix: true,
                    ..TargetAffix::default()
                },
                TargetAffix {
                    nid: Some(501),
                    display_text: "+12% Critical Strike Chance".into(),
                    is_greater_affix: false,
                    ..TargetAffix::default()
                },
            ],
            ..TargetItem::default()
        };
        let built_leg = build_trade_deep_link(&leg, ClassId::Paladin, &default_settings);
        let parsed_leg = Url::parse(&built_leg.url).expect("valid URL");
        let params: BTreeMap<String, String> = parsed_leg
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        assert!(!params.contains_key("item"));
        assert!(!params.contains_key("affix"));
        assert_eq!(built_leg.layer2_affix_count, 0);
        assert_eq!(built_leg.unmapped_affixes.len(), 2);
        assert_eq!(built_leg.copy_chips[0], "Aspect of the Expectant");
        assert_eq!(built_leg.copy_chips[1], "+3 Ranks to Blessed Hammer");

        // Talisman slot builds a valid URL too.
        let charm = TargetItem {
            slot: PaperDollSlotId::Talisman(TalismanSlotId::HoradricSeal),
            display_name: "Horadric Seal".into(),
            rarity: ItemRarity::Unique,
            ..TargetItem::default()
        };
        let built_charm = build_trade_deep_link(&charm, ClassId::Paladin, &default_settings);
        assert!(built_charm.url.starts_with(DIABLO_TRADE_BASE_URL));
    }

    #[test]
    fn build_trade_deep_link_falls_back_defensively_on_hostile_loaded_base_url() {
        let hostile_bases = [
            "http://diablo.trade/listings/items",
            "https://evil.example/listings/items",
            "https://user@diablo.trade/listings/items",
            "https://diablo.trade:8443/listings/items",
            "javascript:alert(1)",
        ];
        let item = TargetItem {
            slot: PaperDollSlotId::Gear(GearSlotId::Helm),
            display_name: "Heir of Perdition".into(),
            rarity: ItemRarity::Mythic,
            ..TargetItem::default()
        };

        for bad_base in hostile_bases {
            let mut settings = TradeSettings::default();
            settings.template.base_url = bad_base.to_string();
            let built = build_trade_deep_link(&item, ClassId::Paladin, &settings);
            let parsed = Url::parse(&built.url).expect("fallback URL must parse");
            assert_eq!(parsed.scheme(), "https");
            assert_eq!(parsed.host_str(), Some("diablo.trade"));
            assert!(parsed.username().is_empty());
            assert!(parsed.port().is_none());
            assert!(built.url.starts_with(DIABLO_TRADE_BASE_URL));
        }
    }

    #[test]
    fn calibrate_template_from_browser_url_validates_host_and_updates_keys_offline() {
        let base = TradeFilterTemplate::default();
        assert!(
            calibrate_template_from_browser_url(&base, "https://evil.com/items?mode=1").is_err()
        );
        assert!(
            calibrate_template_from_browser_url(&base, "http://diablo.trade/listings/items")
                .is_err()
        );
        assert!(
            calibrate_template_from_browser_url(
                &base,
                "https://diablo.trade:8443/listings/items?mode=season"
            )
            .is_err()
        );

        let calibrated = calibrate_template_from_browser_url(
            &base,
            "https://diablo.trade/listings/items?realm=eternal%20hardcore&category=helm&unique=Heir%20of%20Perdition&stat=crit_chance#results",
        )
        .expect("valid browser URL calibrates template");

        assert_eq!(calibrated.base_url, "https://diablo.trade/listings/items");
        assert_eq!(calibrated.param_mode, "realm");
        assert_eq!(calibrated.param_slot, "category");
        assert_eq!(calibrated.param_item, "unique");
        assert_eq!(calibrated.param_affix, "stat");
        assert_eq!(
            calibrated
                .mode_values
                .get("eternal_hardcore")
                .map(String::as_str),
            Some("eternal hardcore")
        );
    }

    #[test]
    fn normalize_copy_chip_text_strips_unresolved_placeholders_without_emitting_x() {
        assert_eq!(
            normalize_copy_chip_text("{value1} Regeneration"),
            "Regeneration"
        );
        assert_eq!(normalize_copy_chip_text("X Regeneration"), "Regeneration");
        assert_eq!(
            normalize_copy_chip_text("+ {value1} Resistance"),
            "Resistance"
        );
        assert_eq!(normalize_copy_chip_text("+ to {value1} Skills"), "Skills");
        assert_eq!(
            normalize_copy_chip_text("x {value1} Damage Multiplier"),
            "Damage Multiplier"
        );
        assert_eq!(
            normalize_copy_chip_text("102.6% {value1} Damage"),
            "102.6% Damage"
        );
        assert_eq!(normalize_copy_chip_text("+{value2} to {value1}"), "");
        assert_eq!(
            normalize_copy_chip_text("+15% Attack Speed & Crit"),
            "+15% Attack Speed & Crit"
        );
        assert_eq!(
            normalize_copy_chip_text("+3 Ranks to Blessed Hammer"),
            "+3 Ranks to Blessed Hammer"
        );
    }
}
