//! Native Diablo IV `LootFilterPreset` validation and custom CRUD helpers.

use thiserror::Error;

use crate::model::{BuildPack, LootFilterPreset, LootFilterSource};

/// Maximum allowed byte length (`64 KiB`) for a Loot Filter name or payload string.
pub const MAX_LOOT_FILTER_BYTES: usize = 64 * 1024;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum LootFilterError {
    #[error("loot filter name cannot be empty or whitespace")]
    EmptyName,
    #[error("loot filter payload cannot be empty or whitespace")]
    EmptyCode,
    #[error("loot filter name exceeds {max} byte limit (got {len} bytes)")]
    NameTooLarge { len: usize, max: usize },
    #[error("loot filter payload exceeds {max} byte limit (got {len} bytes)")]
    CodeTooLarge { len: usize, max: usize },
    #[error("custom loot filter '{0}' not found")]
    NotFound(String),
}

/// Validates a Loot Filter preset name and payload string:
/// rejects empty/whitespace strings and strings exceeding `64 KiB`.
pub fn validate_loot_filter(name: &str, code: &str) -> Result<(String, String), LootFilterError> {
    if name.len() > MAX_LOOT_FILTER_BYTES {
        return Err(LootFilterError::NameTooLarge {
            len: name.len(),
            max: MAX_LOOT_FILTER_BYTES,
        });
    }
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        return Err(LootFilterError::EmptyName);
    }

    if code.len() > MAX_LOOT_FILTER_BYTES {
        return Err(LootFilterError::CodeTooLarge {
            len: code.len(),
            max: MAX_LOOT_FILTER_BYTES,
        });
    }
    let trimmed_code = code.trim();
    if trimmed_code.is_empty() {
        return Err(LootFilterError::EmptyCode);
    }

    Ok((trimmed_name.to_string(), trimmed_code.to_string()))
}

fn slugify_filter_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut prev_sep = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep && !out.is_empty() {
            out.push('_');
            prev_sep = true;
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "filter".to_string()
    } else {
        trimmed.to_string()
    }
}

fn next_unique_custom_id(filters: &[LootFilterPreset], name: &str) -> String {
    let base = format!("custom_{}", slugify_filter_name(name));
    if !filters.iter().any(|f| f.id == base) {
        return base;
    }
    let mut suffix = 2usize;
    loop {
        let candidate = format!("{base}_{suffix}");
        if !filters.iter().any(|f| f.id == candidate) {
            return candidate;
        }
        suffix += 1;
    }
}

/// Validates and appends a new custom [`LootFilterPreset`] with a unique deterministic ID.
pub fn add_custom_loot_filter(
    filters: &mut Vec<LootFilterPreset>,
    name: &str,
    code: &str,
) -> Result<LootFilterPreset, LootFilterError> {
    let (clean_name, clean_code) = validate_loot_filter(name, code)?;
    let id = next_unique_custom_id(filters, &clean_name);
    let preset = LootFilterPreset {
        id,
        name: clean_name,
        code: clean_code,
        source: LootFilterSource::Custom,
    };
    filters.push(preset.clone());
    Ok(preset)
}

/// Validates and updates an existing custom [`LootFilterPreset`] in place.
pub fn update_custom_loot_filter(
    filters: &mut [LootFilterPreset],
    preset_id: &str,
    name: &str,
    code: &str,
) -> Result<LootFilterPreset, LootFilterError> {
    let (clean_name, clean_code) = validate_loot_filter(name, code)?;
    let Some(entry) = filters.iter_mut().find(|f| f.id == preset_id) else {
        return Err(LootFilterError::NotFound(preset_id.to_string()));
    };
    entry.name = clean_name;
    entry.code = clean_code;
    Ok(entry.clone())
}

/// Removes an existing custom [`LootFilterPreset`] by ID and returns it.
pub fn delete_custom_loot_filter(
    filters: &mut Vec<LootFilterPreset>,
    preset_id: &str,
) -> Result<LootFilterPreset, LootFilterError> {
    let Some(idx) = filters.iter().position(|f| f.id == preset_id) else {
        return Err(LootFilterError::NotFound(preset_id.to_string()));
    };
    Ok(filters.remove(idx))
}

/// Resolves a Loot Filter preset by ID across the active build's embedded Maxroll filters
/// first, then app-level custom filters.
pub fn find_loot_filter<'a>(
    pack: &'a BuildPack,
    custom_filters: &'a [LootFilterPreset],
    preset_id: &str,
) -> Option<&'a LootFilterPreset> {
    pack.loot_filters
        .iter()
        .find(|f| f.id == preset_id)
        .or_else(|| custom_filters.iter().find(|f| f.id == preset_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_loot_filter_rejects_empty_whitespace_and_oversized_inputs() {
        assert_eq!(
            validate_loot_filter("", "VALID_FILTER"),
            Err(LootFilterError::EmptyName)
        );
        assert_eq!(
            validate_loot_filter("   \t\n ", "VALID_FILTER"),
            Err(LootFilterError::EmptyName)
        );
        assert_eq!(
            validate_loot_filter("My Filter", ""),
            Err(LootFilterError::EmptyCode)
        );
        assert_eq!(
            validate_loot_filter("My Filter", "   \r\n "),
            Err(LootFilterError::EmptyCode)
        );

        let exact_max = "A".repeat(MAX_LOOT_FILTER_BYTES);
        let (ok_name, ok_code) =
            validate_loot_filter("  Strict Bossing  ", &exact_max).expect("exact 64 KiB allowed");
        assert_eq!(ok_name, "Strict Bossing");
        assert_eq!(ok_code.len(), MAX_LOOT_FILTER_BYTES);

        let too_large_code = "A".repeat(MAX_LOOT_FILTER_BYTES + 1);
        assert_eq!(
            validate_loot_filter("Valid Name", &too_large_code),
            Err(LootFilterError::CodeTooLarge {
                len: MAX_LOOT_FILTER_BYTES + 1,
                max: MAX_LOOT_FILTER_BYTES,
            })
        );

        let too_large_name = "N".repeat(MAX_LOOT_FILTER_BYTES + 1);
        assert_eq!(
            validate_loot_filter(&too_large_name, "VALID_CODE"),
            Err(LootFilterError::NameTooLarge {
                len: MAX_LOOT_FILTER_BYTES + 1,
                max: MAX_LOOT_FILTER_BYTES,
            })
        );
    }

    #[test]
    fn custom_loot_filter_crud_generates_unique_ids_updates_and_deletes() {
        let mut filters = Vec::new();
        let first = add_custom_loot_filter(&mut filters, "Pit Push", "CODE_V1").expect("add 1");
        let second = add_custom_loot_filter(&mut filters, "Pit Push", "CODE_V2").expect("add 2");
        assert_eq!(first.source, LootFilterSource::Custom);
        assert_eq!(first.id, "custom_pit_push");
        assert_eq!(second.id, "custom_pit_push_2");
        assert_eq!(filters.len(), 2);

        let updated = update_custom_loot_filter(
            &mut filters,
            &second.id,
            "Pit Push Strict",
            "CODE_V2_STRICT",
        )
        .expect("update");
        assert_eq!(updated.name, "Pit Push Strict");
        assert_eq!(updated.code, "CODE_V2_STRICT");

        assert_eq!(
            update_custom_loot_filter(&mut filters, "missing_id", "X", "Y"),
            Err(LootFilterError::NotFound("missing_id".into()))
        );

        let removed = delete_custom_loot_filter(&mut filters, &first.id).expect("delete");
        assert_eq!(removed.id, first.id);
        assert_eq!(filters.len(), 1);
        assert_eq!(
            delete_custom_loot_filter(&mut filters, &first.id),
            Err(LootFilterError::NotFound(first.id))
        );
    }

    #[test]
    fn find_loot_filter_resolves_pack_and_custom_filters() {
        let pack = BuildPack {
            loot_filters: vec![LootFilterPreset {
                id: "maxroll_strict".into(),
                name: "Maxroll Strict".into(),
                code: "MAXROLL_STRICT_CODE".into(),
                source: LootFilterSource::Maxroll,
            }],
            ..BuildPack::default()
        };
        let mut custom = Vec::new();
        let added = add_custom_loot_filter(&mut custom, "Personal", "MY_CODE").expect("add");

        assert_eq!(
            find_loot_filter(&pack, &custom, "maxroll_strict").map(|f| f.code.as_str()),
            Some("MAXROLL_STRICT_CODE")
        );
        assert_eq!(
            find_loot_filter(&pack, &custom, &added.id).map(|f| f.code.as_str()),
            Some("MY_CODE")
        );
        assert_eq!(find_loot_filter(&pack, &custom, "nonexistent"), None);
    }
}
