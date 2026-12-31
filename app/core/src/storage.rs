use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Deserialize;
use thiserror::Error;

use crate::model::{PersistedState, STATE_SCHEMA_VERSION};
use crate::paths::AppPaths;

pub const STATE_FILENAME: &str = "state.json";
pub const STATE_BACKUP_FILENAME: &str = "state.json.bak";
pub const STATE_CORRUPT_FILENAME: &str = "state.json.corrupt";

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Deserialize)]
struct SchemaHeader {
    #[serde(default)]
    schema_version: Option<u32>,
}

enum ParsedState {
    Valid(Box<PersistedState>),
    NewerSchema { found: u32 },
    Corrupt,
}

fn parse_state_bytes(bytes: &[u8]) -> ParsedState {
    if let Ok(header) = serde_json::from_slice::<SchemaHeader>(bytes)
        && let Some(found) = header.schema_version
        && found > STATE_SCHEMA_VERSION
    {
        return ParsedState::NewerSchema { found };
    }

    match serde_json::from_slice::<PersistedState>(bytes) {
        Ok(state) => {
            if state.schema_version > STATE_SCHEMA_VERSION {
                ParsedState::NewerSchema {
                    found: state.schema_version,
                }
            } else {
                ParsedState::Valid(Box::new(state))
            }
        }
        Err(_) => ParsedState::Corrupt,
    }
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = OsString::from(path.as_os_str());
    os.push(suffix);
    PathBuf::from(os)
}

fn write_file_atomic(target: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_suffix = format!(".tmp.{}.{seq}", std::process::id());
    let tmp_path = append_suffix(target, &tmp_suffix);

    let write_res = (|| -> Result<(), std::io::Error> {
        let mut file = File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&tmp_path, target) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    Ok(())
}

fn move_corrupt_primary_aside(
    state_path: &Path,
    corrupt_path: &Path,
) -> Result<(), std::io::Error> {
    if !state_path.exists() {
        return Ok(());
    }
    if corrupt_path.exists() {
        let _ = fs::remove_file(corrupt_path);
    }
    fs::rename(state_path, corrupt_path)
}

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("I/O error while accessing state store: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("refusing to overwrite newer state schema version {found} (supported: {supported})")]
    IncompatibleNewerSchema { found: u32, supported: u32 },
}

/// Typed load outcome returned by [`StateStore::load`].
/// Starter seeding stays decoupled in Ticket 03 (`CompanionSession::from_load_outcome`).
#[derive(Debug, Clone, PartialEq)]
pub enum LoadOutcome {
    /// Valid `state.json` loaded cleanly.
    Loaded(PersistedState),
    /// Fresh install (no `state.json` present); callers should seed without warning.
    NotFound,
    /// Primary `state.json` was corrupt, moved to `state.json.corrupt` without clobbering
    /// valid `state.json.bak`, and state was recovered from `.bak`.
    RecoveredFromBackup(PersistedState),
    /// Primary `state.json` failed to parse and no valid `state.json.bak` could be recovered.
    DoubleCorrupt,
    /// Persisted state carries `schema_version > STATE_SCHEMA_VERSION`; callers must refuse overwrite.
    IncompatibleNewerSchema { found: u32, supported: u32 },
}

#[derive(Debug, Clone)]
pub struct StateStore {
    data_dir: PathBuf,
}

impl StateStore {
    pub fn new(data_dir: PathBuf) -> Self {
        Self { data_dir }
    }

    pub fn from_paths(paths: &AppPaths) -> Self {
        Self::new(paths.data_dir.clone())
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn state_path(&self) -> PathBuf {
        self.data_dir.join(STATE_FILENAME)
    }

    pub fn backup_path(&self) -> PathBuf {
        self.data_dir.join(STATE_BACKUP_FILENAME)
    }

    pub fn corrupt_path(&self) -> PathBuf {
        self.data_dir.join(STATE_CORRUPT_FILENAME)
    }

    fn load_from_backup_only(&self) -> Result<LoadOutcome, StorageError> {
        let backup_path = self.backup_path();
        let bak_bytes = match fs::read(&backup_path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Ok(LoadOutcome::NotFound);
            }
            Err(err) => return Err(StorageError::Io(err)),
        };
        match parse_state_bytes(&bak_bytes) {
            ParsedState::Valid(bak_state) => Ok(LoadOutcome::RecoveredFromBackup(*bak_state)),
            ParsedState::NewerSchema { found } => Ok(LoadOutcome::IncompatibleNewerSchema {
                found,
                supported: STATE_SCHEMA_VERSION,
            }),
            ParsedState::Corrupt => Ok(LoadOutcome::DoubleCorrupt),
        }
    }

    pub fn load(&self) -> Result<LoadOutcome, StorageError> {
        let state_path = self.state_path();
        let primary_bytes = match fs::read(&state_path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                // Check `state.json.bak` before treating the install as fresh (`SP1`).
                return self.load_from_backup_only();
            }
            Err(err) => return Err(StorageError::Io(err)),
        };

        match parse_state_bytes(&primary_bytes) {
            ParsedState::Valid(state) => Ok(LoadOutcome::Loaded(*state)),
            ParsedState::NewerSchema { found } => Ok(LoadOutcome::IncompatibleNewerSchema {
                found,
                supported: STATE_SCHEMA_VERSION,
            }),
            ParsedState::Corrupt => {
                let backup_path = self.backup_path();
                match fs::read(&backup_path) {
                    Ok(bak_bytes) => match parse_state_bytes(&bak_bytes) {
                        ParsedState::Valid(bak_state) => {
                            // Move corrupt primary aside without overwriting valid `.bak`.
                            move_corrupt_primary_aside(&state_path, &self.corrupt_path())?;
                            Ok(LoadOutcome::RecoveredFromBackup(*bak_state))
                        }
                        ParsedState::NewerSchema { found } => {
                            Ok(LoadOutcome::IncompatibleNewerSchema {
                                found,
                                supported: STATE_SCHEMA_VERSION,
                            })
                        }
                        ParsedState::Corrupt => {
                            move_corrupt_primary_aside(&state_path, &self.corrupt_path())?;
                            Ok(LoadOutcome::DoubleCorrupt)
                        }
                    },
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                        move_corrupt_primary_aside(&state_path, &self.corrupt_path())?;
                        Ok(LoadOutcome::DoubleCorrupt)
                    }
                    Err(err) => Err(StorageError::Io(err)),
                }
            }
        }
    }

    pub fn save(&self, state: &PersistedState) -> Result<PathBuf, StorageError> {
        if state.schema_version > STATE_SCHEMA_VERSION {
            return Err(StorageError::IncompatibleNewerSchema {
                found: state.schema_version,
                supported: STATE_SCHEMA_VERSION,
            });
        }

        fs::create_dir_all(&self.data_dir)?;

        let state_path = self.state_path();
        let mut snapshot = state.clone();
        snapshot.schema_version = STATE_SCHEMA_VERSION;
        let payload = serde_json::to_vec_pretty(&snapshot)?;

        if state_path.exists() {
            let existing = fs::read(&state_path)?;
            match parse_state_bytes(&existing) {
                ParsedState::NewerSchema { found } => {
                    return Err(StorageError::IncompatibleNewerSchema {
                        found,
                        supported: STATE_SCHEMA_VERSION,
                    });
                }
                ParsedState::Valid(_) => {
                    if existing == payload {
                        return Ok(state_path);
                    }
                    // Rotate previous valid snapshot atomically into state.json.bak.
                    write_file_atomic(&self.backup_path(), &existing)?;
                }
                ParsedState::Corrupt => {
                    // Never rotate a corrupt primary over a valid backup.
                    move_corrupt_primary_aside(&state_path, &self.corrupt_path())?;
                }
            }
        }

        write_file_atomic(&state_path, &payload)?;
        Ok(state_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        BuildPack, BuildProgress, ClassId, ClassMechanic, GearSlotId, ItemRarity, LootFilterPreset,
        LootFilterSource, PaperDollSlotId, ProgressionPhase, ProgressionProfile, SlotChecklist,
        TalismanSlotId, TargetItem,
    };
    use std::collections::BTreeMap;
    use std::fs;

    fn sample_persisted_state(build_name: &str, note: &str) -> PersistedState {
        let mut target_items = BTreeMap::new();
        target_items.insert(
            PaperDollSlotId::Gear(GearSlotId::Helm),
            TargetItem {
                slot: PaperDollSlotId::Gear(GearSlotId::Helm),
                item_id: "Helm_Legendary_01".into(),
                display_name: "Crown of Lucion".into(),
                base_type: "Helm".into(),
                rarity: ItemRarity::Unique,
                item_power: 800,
                target_masterwork: 12,
                ..TargetItem::default()
            },
        );
        target_items.insert(
            PaperDollSlotId::Talisman(TalismanSlotId::Charm1),
            TargetItem {
                slot: PaperDollSlotId::Talisman(TalismanSlotId::Charm1),
                item_id: "Talisman_Charm_01".into(),
                display_name: "Frost Charm".into(),
                base_type: "Charm".into(),
                rarity: ItemRarity::Legendary,
                talisman_set_id: Some("Talisman_Sorc_02".into()),
                ..TargetItem::default()
            },
        );

        let profile = ProgressionProfile {
            id: "lv_1_15".into(),
            display_name: "Lv 1–15".into(),
            phase: ProgressionPhase::Leveling {
                min_level: 1,
                max_level: 15,
            },
            skill_point_budget: 15,
            class_mechanic: Some(ClassMechanic::PaladinOath {
                oath: "Judicator".into(),
            }),
            class_mechanic_unlock_level: 15,
            target_items,
            ..ProgressionProfile::default()
        };

        let pack = BuildPack {
            id: "custom_paladin_1".into(),
            name: build_name.into(),
            class: ClassId::Paladin,
            season: 16,
            profiles: vec![profile],
            loot_filters: vec![LootFilterPreset {
                id: "maxroll_light".into(),
                name: "Maxroll Light".into(),
                code: "FILTER_CODE_V1".into(),
                source: LootFilterSource::Maxroll,
            }],
            ..BuildPack::default()
        };

        let mut progress = BuildProgress {
            active_profile_id: "lv_1_15".into(),
            level: 10,
            paragon_points: 0,
            ..BuildProgress::default()
        };
        progress.leveling_checklists.insert(
            PaperDollSlotId::Gear(GearSlotId::Helm),
            SlotChecklist {
                found: true,
                aspect: true,
                tempered: false,
                masterwork_rank: 0,
                notes: note.into(),
            },
        );
        progress.endgame_checklists.insert(
            PaperDollSlotId::Talisman(TalismanSlotId::Charm1),
            SlotChecklist {
                found: false,
                aspect: false,
                tempered: false,
                masterwork_rank: 0,
                notes: "Farm in Pit".into(),
            },
        );

        let mut progress_by_build = BTreeMap::new();
        progress_by_build.insert(pack.id.clone(), progress);

        PersistedState {
            schema_version: STATE_SCHEMA_VERSION,
            active_build_id: pack.id.clone(),
            builds: vec![pack],
            progress_by_build,
            custom_loot_filters: Vec::new(),
            trade_settings: Default::default(),
            rail_collapsed: false,
            check_updates_on_startup: false,
        }
    }

    #[test]
    fn fresh_install_returns_not_found_without_creating_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = StateStore::new(dir.path().join("fresh"));

        let outcome = store.load().expect("load fresh");
        assert_eq!(outcome, LoadOutcome::NotFound);
        assert!(!store.state_path().exists());
        assert!(!store.backup_path().exists());
    }

    #[test]
    fn atomic_save_round_trips_non_empty_gear_and_talisman_maps_and_rotates_backup() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = StateStore::new(dir.path().to_path_buf());

        let state_v1 = sample_persisted_state("Blessed Hammer v1", "First note");
        store.save(&state_v1).expect("save v1");
        assert!(store.state_path().exists());
        assert!(
            !store.backup_path().exists(),
            "first save has no prior snapshot"
        );

        let loaded_v1 = store.load().expect("load v1");
        assert_eq!(loaded_v1, LoadOutcome::Loaded(state_v1.clone()));

        let state_v2 = sample_persisted_state("Blessed Hammer v2", "Updated note");
        store.save(&state_v2).expect("save v2");
        assert!(
            store.backup_path().exists(),
            "second save must rotate v1 to .bak"
        );

        let loaded_v2 = store.load().expect("load v2");
        assert_eq!(loaded_v2, LoadOutcome::Loaded(state_v2));

        let bak_state: PersistedState =
            serde_json::from_slice(&fs::read(store.backup_path()).expect("read bak"))
                .expect("valid bak json");
        assert_eq!(bak_state, state_v1);
    }

    #[test]
    fn load_tolerates_unknown_json_fields_under_current_schema() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = StateStore::new(dir.path().to_path_buf());

        let state = sample_persisted_state("Unknown Field Tolerant", "Keep me");
        let mut val = serde_json::to_value(&state).expect("to value");
        val.as_object_mut()
            .expect("root object")
            .insert("future_optional_flag".into(), serde_json::json!(true));
        fs::write(
            store.state_path(),
            serde_json::to_vec_pretty(&val).expect("serialize"),
        )
        .expect("write state");

        let outcome = store.load().expect("load with unknown field");
        assert_eq!(outcome, LoadOutcome::Loaded(state));
    }

    #[test]
    fn corrupt_primary_recovers_from_backup_and_moves_primary_to_corrupt_without_clobbering_bak() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = StateStore::new(dir.path().to_path_buf());

        let state_v1 = sample_persisted_state("Stable V1", "Preserved in bak");
        let state_v2 = sample_persisted_state("Stable V2", "Will be corrupted");
        store.save(&state_v1).expect("save v1");
        store.save(&state_v2).expect("save v2");

        let bak_before = fs::read(store.backup_path()).expect("read bak before");
        let corrupt_payload = b"{ this is not valid json !!!";
        fs::write(store.state_path(), corrupt_payload).expect("corrupt primary");

        let outcome = store.load().expect("load corrupt primary");
        assert_eq!(outcome, LoadOutcome::RecoveredFromBackup(state_v1));

        // Corrupt primary moved to state.json.corrupt
        assert!(store.corrupt_path().exists());
        assert_eq!(
            fs::read(store.corrupt_path()).expect("read corrupt"),
            corrupt_payload
        );
        // Valid .bak was NOT overwritten
        assert_eq!(
            fs::read(store.backup_path()).expect("read bak after"),
            bak_before
        );
    }

    #[test]
    fn double_corrupt_returns_typed_outcome_when_both_primary_and_backup_fail_to_parse() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = StateStore::new(dir.path().to_path_buf());

        fs::write(store.state_path(), b"{broken primary").expect("write broken primary");
        fs::write(store.backup_path(), b"{broken backup").expect("write broken backup");

        let outcome = store.load().expect("load double corrupt");
        assert_eq!(outcome, LoadOutcome::DoubleCorrupt);
        assert!(store.corrupt_path().exists());
    }

    #[test]
    fn incompatible_newer_schema_is_reported_and_refuses_overwrite() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = StateStore::new(dir.path().to_path_buf());

        let newer_json = br#"{
            "schema_version": 2,
            "active_build_id": "future_build",
            "new_required_v2_field": { "nested": [1, 2, 3] }
        }"#;
        fs::write(store.state_path(), newer_json).expect("write v2 state");

        let outcome = store.load().expect("load newer schema");
        assert_eq!(
            outcome,
            LoadOutcome::IncompatibleNewerSchema {
                found: 2,
                supported: STATE_SCHEMA_VERSION,
            }
        );

        // Refusing to overwrite newer schema file on disk
        let attempt = store.save(&sample_persisted_state("Attempt Overwrite", "Must fail"));
        assert!(matches!(
            attempt,
            Err(StorageError::IncompatibleNewerSchema {
                found: 2,
                supported: 1
            })
        ));
        // Disk contents remained untouched
        assert_eq!(
            fs::read(store.state_path()).expect("read untouched v2"),
            newer_json
        );
        assert!(!store.corrupt_path().exists());
    }

    #[test]
    fn corrupt_primary_without_backup_returns_double_corrupt_and_preserves_corrupt_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = StateStore::new(dir.path().to_path_buf());

        let corrupt_payload = b"not json";
        fs::write(store.state_path(), corrupt_payload).expect("write corrupt");

        let outcome = store.load().expect("load");
        assert_eq!(outcome, LoadOutcome::DoubleCorrupt);
        assert_eq!(
            fs::read(store.corrupt_path()).expect("read corrupt"),
            corrupt_payload
        );
    }

    #[test]
    fn saving_over_corrupt_primary_preserves_existing_valid_backup() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = StateStore::new(dir.path().to_path_buf());

        let state_v1 = sample_persisted_state("Valid V1", "Safe in bak");
        let state_v2 = sample_persisted_state("Valid V2", "Replaced");
        let state_v3 = sample_persisted_state("Valid V3", "Fresh save");
        store.save(&state_v1).expect("save v1");
        store.save(&state_v2).expect("save v2");
        let bak_before = fs::read(store.backup_path()).expect("read bak before");

        fs::write(store.state_path(), b"{corrupted primary").expect("corrupt primary");
        store.save(&state_v3).expect("save v3");

        assert_eq!(
            fs::read(store.backup_path()).expect("read bak after"),
            bak_before,
            "corrupt primary must never overwrite valid .bak"
        );
        assert!(store.corrupt_path().exists());
        assert_eq!(
            store.load().expect("load v3"),
            LoadOutcome::Loaded(state_v3)
        );
    }

    #[test]
    fn missing_primary_with_backup_checks_bak_before_not_found() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = StateStore::new(dir.path().to_path_buf());

        let state_v1 = sample_persisted_state("Recovered From Missing Primary", "Level 41 note");
        let state_v2 = sample_persisted_state("Will Be Removed", "Gone");
        store.save(&state_v1).expect("save v1");
        store.save(&state_v2).expect("save v2 rotates v1 to .bak");

        fs::remove_file(store.state_path()).expect("remove primary state.json");
        assert!(!store.state_path().exists());
        assert!(store.backup_path().exists());

        // Valid `.bak` recovers instead of returning NotFound.
        assert_eq!(
            store.load().expect("load missing primary with valid bak"),
            LoadOutcome::RecoveredFromBackup(state_v1)
        );

        // Corrupt `.bak` with missing primary returns DoubleCorrupt.
        fs::write(store.backup_path(), b"{corrupt bak").expect("corrupt bak");
        assert_eq!(
            store.load().expect("load missing primary with corrupt bak"),
            LoadOutcome::DoubleCorrupt
        );

        // Newer schema `.bak` with missing primary returns IncompatibleNewerSchema.
        fs::write(
            store.backup_path(),
            br#"{"schema_version": 99, "active_build_id": "future"}"#,
        )
        .expect("newer bak");
        assert_eq!(
            store.load().expect("load missing primary with newer bak"),
            LoadOutcome::IncompatibleNewerSchema {
                found: 99,
                supported: STATE_SCHEMA_VERSION,
            }
        );

        // Removing `.bak` too yields NotFound.
        fs::remove_file(store.backup_path()).expect("remove bak");
        assert_eq!(
            store.load().expect("neither primary nor bak"),
            LoadOutcome::NotFound
        );
    }
}
