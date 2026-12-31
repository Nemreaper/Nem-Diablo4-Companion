use std::path::Path;

use nem_diablo4_window::self_update::{
    TargetPlatform, parse_sha256sums, validate_asset_hop0_url, verify_api_digest_matches,
};
use nem_diablo4_window::self_update_config::{
    APP_DISPLAY_NAME, CURRENT_VERSION, DATA_DIR_NAME, REPO_NAME, build_relaunch_args,
    default_data_dir, diablo4_companion_self_update_config,
};
use nem_diablo4_window::updater::{
    RELEASES_API_URL, RELEASES_PAGE_URL, validate_allowed_url, validate_release_page_url,
};

#[test]
fn self_update_config_matches_nem_diablo4_companion_contract() {
    let temp = tempfile::tempdir().expect("tempdir");
    let cfg = diablo4_companion_self_update_config(temp.path().to_path_buf(), None);

    assert_eq!(cfg.repo_name, REPO_NAME);
    assert_eq!(cfg.repo_name, "Nem-Diablo4-Companion");
    assert_eq!(cfg.app_display_name, APP_DISPLAY_NAME);
    assert_eq!(cfg.app_display_name, "Nem Diablo 4 Companion");
    assert_eq!(
        cfg.windows_zip_pattern,
        "Nem-Diablo4-Companion-v{version}-windows-x64.zip"
    );
    assert_eq!(
        cfg.macos_zip_pattern,
        "Nem-Diablo4-Companion-v{version}-macos-universal.zip"
    );
    assert_eq!(cfg.windows_primary_exe, "NemDiablo4Companion.exe");
    assert!(cfg.windows_companion_exes.is_empty());
    assert_eq!(cfg.macos_app_bundle, "Nem Diablo 4 Companion.app");
    assert_eq!(cfg.macos_primary_exe, "NemDiablo4Companion");
    assert_eq!(cfg.data_dir, temp.path());
    assert_eq!(
        cfg.user_agent,
        format!("Nem-Diablo4-Companion/{CURRENT_VERSION}")
    );
    assert!(cfg.relaunch_args.is_empty());
}

#[test]
fn expected_asset_names_hop0_urls_and_sha256sums_match_release_layout() {
    let temp = tempfile::tempdir().expect("tempdir");
    let cfg = diablo4_companion_self_update_config(temp.path().to_path_buf(), None);

    let win_asset = cfg
        .expected_asset_name(TargetPlatform::Windows, "0.2.0")
        .expect("windows asset name");
    assert_eq!(win_asset, "Nem-Diablo4-Companion-v0.2.0-windows-x64.zip");

    let mac_asset = cfg
        .expected_asset_name(TargetPlatform::MacOs, "0.2.0")
        .expect("macos asset name");
    assert_eq!(
        mac_asset,
        "Nem-Diablo4-Companion-v0.2.0-macos-universal.zip"
    );

    assert_eq!(
        cfg.expected_asset_name(TargetPlatform::Other, "0.2.0"),
        None
    );

    let hop0 = cfg.hop0_asset_url("0.2.0", &win_asset);
    assert_eq!(
        hop0,
        "https://github.com/Nemreaper/Nem-Diablo4-Companion/releases/download/v0.2.0/Nem-Diablo4-Companion-v0.2.0-windows-x64.zip"
    );

    validate_asset_hop0_url(&hop0, cfg.repo_name, "0.2.0", &win_asset)
        .expect("canonical hop-0 URL must pass verification");

    let hash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let sums = format!("{hash}  {win_asset}\n");
    assert_eq!(
        parse_sha256sums(&sums, &win_asset).expect("parse sha256sums"),
        hash
    );
    verify_api_digest_matches(hash, Some(&format!("sha256:{hash}")))
        .expect("matching api digest passes");
    assert!(
        verify_api_digest_matches(
            hash,
            Some("sha256:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff")
        )
        .is_err()
    );

    assert!(validate_allowed_url(RELEASES_API_URL).is_ok());
    assert!(validate_release_page_url(RELEASES_PAGE_URL).is_ok());
    assert!(
        validate_release_page_url("https://github.com/OtherUser/Nem-Diablo4-Companion/releases/v1")
            .is_err()
    );
}

#[test]
fn relaunch_args_absolutize_relative_data_dir() {
    let relative = Path::new("relative-d4-data");
    let args = build_relaunch_args(Some(relative));
    assert_eq!(args.len(), 2);
    assert_eq!(args[0], "--data-dir");
    let resolved = Path::new(&args[1]);
    assert!(
        resolved.is_absolute(),
        "expected absolute path, got: {}",
        args[1]
    );
    assert!(resolved.ends_with("relative-d4-data"));

    let temp = tempfile::tempdir().expect("tempdir");
    let cfg = diablo4_companion_self_update_config(temp.path().to_path_buf(), Some(relative));
    assert_eq!(cfg.relaunch_args, args);
}

#[test]
fn default_data_dir_ends_with_nem_diablo4_companion() {
    let dir = default_data_dir();
    assert_eq!(
        dir.file_name().and_then(|s| s.to_str()),
        Some(DATA_DIR_NAME)
    );
}

#[test]
fn updater_source_files_preserve_lf_only_line_endings() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    for rel in [
        "src/self_update.rs",
        "src/self_update_config.rs",
        "src/updater.rs",
    ] {
        let bytes = std::fs::read(manifest_dir.join(rel))
            .unwrap_or_else(|e| panic!("failed to read {rel}: {e}"));
        assert!(
            !bytes.contains(&b'\r'),
            "Option A1 updater file {rel} must be LF-only (found CR byte)"
        );
    }
}
