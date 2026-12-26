use super::*;
use serde_json::json;
use tauri::test::{mock_builder, mock_context, noop_assets};

const STABLE_FEED: &str = "https://github.com/hgmlabs/tugboat/releases/latest/download/latest.json";

#[test]
fn status_reports_the_running_build_only_with_its_version() {
    let app = mock_builder().build(mock_context(noop_assets())).unwrap();
    let mut state = State::new(true);
    let status = serde_json::to_value(state.snapshot(app.handle(), false)).unwrap();
    assert_eq!(
        status.get("installedBuildNumber"),
        Some(&json!(RELEASE_BUILD_NUMBER))
    );
    assert_eq!(
        status["installedVersion"],
        app.package_info().version.to_string()
    );

    state.phase = Phase::Recovery {
        message: "Fixture failed to reopen".into(),
        version: Some("5.0.0".into()),
        can_reopen: true,
    };
    let recovery = serde_json::to_value(state.snapshot(app.handle(), false)).unwrap();
    assert_eq!(recovery["installedVersion"], "5.0.0");
    assert_eq!(recovery.get("installedBuildNumber"), Some(&Value::Null));
}

#[test]
fn only_production_identity_can_enable_the_updater() {
    assert!(production_identity(false, "sh.brig.desktop"));
    assert!(!production_identity(false, "sh.brig.desktop.dev"));
    assert!(!production_identity(true, "sh.brig.desktop"));
    assert!(!production_identity(true, "sh.brig.desktop.dev"));
}

#[test]
fn stable_precedence_rejects_equal_older_and_prerelease_versions() {
    let current = "0.4.1".parse().unwrap();
    for rejected in ["0.4.1", "0.4.0", "0.4.1+build.17", "0.4.2-build.18"] {
        assert!(
            !is_newer(&current, &rejected.parse().unwrap()),
            "{rejected}"
        );
    }
    assert!(is_newer(&current, &"0.4.2".parse().unwrap()));
}

#[test]
fn feed_requires_release_notes_and_the_arm64_artifact_at_the_expected_origin() {
    let endpoint = Url::parse(STABLE_FEED).unwrap();
    let manifest = json!({
        "version": "0.4.2",
        "notes": "Release notes",
        "platforms": { "darwin-aarch64": {
            "url": "https://github.com/reformo/tugboat/releases/download/v0.4.2-build.18/Tugboat.app.tar.gz",
            "signature": "fixture-signature"
        }}
    });
    assert!(read_manifest(&manifest, &endpoint).is_ok());
    for field in ["version", "notes", "platforms"] {
        let mut missing = manifest.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(read_manifest(&missing, &endpoint).is_err(), "{field}");
    }
    for field in ["url", "signature"] {
        let mut missing = manifest.clone();
        missing["platforms"][TARGET]
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(read_manifest(&missing, &endpoint).is_err(), "{field}");
    }
    let mut other = manifest;
    other["platforms"][TARGET]["url"] = json!("https://example.org/Tugboat.app.tar.gz");
    assert!(read_manifest(&other, &endpoint).is_err());
}

#[cfg(target_arch = "aarch64")]
#[test]
fn transferred_releases_restore_both_archive_paths_as_direct_downloads() {
    let mut context = mock_context(noop_assets());
    context.package_info_mut().version = "0.7.3".parse().unwrap();
    let config = context.config_mut();
    config.identifier = "sh.brig.desktop".into();
    let settings: Value = serde_json::from_str(include_str!("../../../tauri.conf.json")).unwrap();
    let mut updater = settings["plugins"]["updater"].clone();
    updater["pubkey"] = json!("fixture-key");
    config.plugins.0.insert("updater".into(), updater);
    let app = mock_builder().build(context).unwrap();
    configure_identity(app.handle(), false).unwrap();
    let endpoint = feed(app.handle()).unwrap();
    assert_eq!(endpoint.as_str(), STABLE_FEED);
    let direct =
        "https://github.com/hgmlabs/tugboat/releases/download/v0.9.0-build.48/Tugboat.app.tar.gz";
    for address in [direct.to_owned(), direct.replace("hgmlabs", "reformo")] {
        let manifest = json!({
            "version": "0.9.0",
            "notes": "Skipped multiple releases",
            "platforms": { (TARGET): { "url": address, "signature": "fixture-signature" }}
        });
        let update = update_from_manifest(app.handle(), &endpoint, manifest)
            .unwrap()
            .unwrap();
        assert_eq!(update.download_url.as_str(), direct);
        assert_eq!(update.signature, "fixture-signature");
        assert_eq!(update.version, "0.9.0");
    }
}

#[test]
fn github_feeds_reject_unrelated_or_malformed_downloads() {
    let endpoint = Url::parse(STABLE_FEED).unwrap();
    let direct =
        "https://github.com/hgmlabs/tugboat/releases/download/v0.9.0-build.48/Tugboat.app.tar.gz";
    for address in [
        direct.replace("hgmlabs", "another-owner"),
        direct.replace("tugboat", "another-repo"),
        direct.replace("github.com", "github.com.example.org"),
        direct.replace("github.com", "user@github.com"),
        direct.replace("https:", "http:"),
        direct.replace("v0.9.0-build.48", "nested/tag"),
        direct.replace("v0.9.0-build.48", "nested%2Ftag"),
        direct.replace("v0.9.0-build.48", ""),
        direct.replace("Tugboat.app", "Other.app"),
        format!("{direct}?download=1"),
        format!("{direct}#other"),
    ] {
        let manifest = json!({
            "version": "0.9.0", "notes": "Release notes",
            "platforms": { (TARGET): { "url": address, "signature": "fixture-signature" }}
        });
        assert!(read_manifest(&manifest, &endpoint).is_err(), "{address}");
    }
}

#[cfg(target_arch = "aarch64")]
mod controlled_feed;
