use jabaz_event_engine::{
    CpsBenchmarkEngine, EncryptedVault, InMemoryKeyProtector, SqliteRepository, VaultError,
    VaultSecrets,
};
use jabaz_models::{
    validate_cps_target, ActivityCategory, ActivitySeverity, AppSettings, CpsBenchmarkConfig,
    CpsBenchmarkMode, ValidationError,
};
use std::time::{Duration, Instant};

#[test]
fn cps_benchmark_clamps_range_and_measures_manual_and_synthetic_cadence() {
    assert_eq!(validate_cps_target(1), Ok(1));
    assert_eq!(validate_cps_target(1000), Ok(1000));
    assert_eq!(validate_cps_target(0), Err(ValidationError::InvalidCpsTarget(0)));
    assert_eq!(
        validate_cps_target(1001),
        Err(ValidationError::InvalidCpsTarget(1001))
    );

    let engine = CpsBenchmarkEngine::new();
    let invalid = engine.start(CpsBenchmarkConfig {
        target_cps: 1500,
        duration_secs: 5,
        mode: CpsBenchmarkMode::ManualInput,
    });
    assert!(invalid.is_err());

    engine
        .start(CpsBenchmarkConfig {
            target_cps: 20,
            duration_secs: 10,
            mode: CpsBenchmarkMode::ManualInput,
        })
        .unwrap();

    // Feed 10 deterministic clicks spaced 50ms apart (~20 CPS)
    let base = Instant::now();
    for i in 0..10 {
        engine.record_event_at(base + Duration::from_millis(i * 50));
    }
    let stats = engine.stop().unwrap();
    assert_eq!(stats.total_events, 10);
    assert!((stats.mean_interval_ms - 50.0).abs() < 0.01);
    assert!(stats.p95_jitter_ms < 0.01);
    assert!(stats.stability_percent > 99.0);
}

#[tokio::test]
async fn cps_synthetic_cadence_runs_within_target_and_stops() {
    let engine = CpsBenchmarkEngine::new();
    let stats = engine
        .run_synthetic_cadence(CpsBenchmarkConfig {
            target_cps: 100,
            duration_secs: 1,
            mode: CpsBenchmarkMode::SyntheticTimer,
        })
        .await
        .unwrap();
    assert!(!stats.running);
    assert!(stats.total_events >= 40 && stats.total_events <= 120);
}

#[test]
fn encrypted_vault_roundtrip_tamper_detection_and_sqlite_redaction() {
    let tmp = tempfile::tempdir().unwrap();
    let vault_path = tmp.path().join("test.vault");
    let protector = Box::new(InMemoryKeyProtector::with_random_key());
    let vault = EncryptedVault::with_protector(vault_path.clone(), protector);

    let secrets = VaultSecrets {
        discord_oauth_access_token: Some("oauth_super_secret_token_abc".into()),
        discord_oauth_refresh_token: Some("refresh_secret_xyz".into()),
        discord_bot_token: Some("BotFakeTokenHeader123456.abcde.signature987654321".into()),
        operator_api_token: Some("op_bearer_secret".into()),
        relay_api_key: Some("relay_secret_key".into()),
    };

    vault.save(&secrets).unwrap();
    let raw_bytes = std::fs::read(&vault_path).unwrap();
    let raw_lossy = String::from_utf8_lossy(&raw_bytes);
    // Plaintext must NEVER appear on disk
    assert!(!raw_lossy.contains("oauth_super_secret_token_abc"));
    assert!(!raw_lossy.contains("refresh_secret_xyz"));
    assert!(!raw_lossy.contains("op_bearer_secret"));

    let loaded = vault.load().unwrap();
    assert_eq!(loaded, secrets);

    // Tamper last ciphertext byte -> AES-GCM authentication tag must fail!
    let mut tampered = raw_bytes.clone();
    let last_idx = tampered.len() - 1;
    tampered[last_idx] ^= 0xFF;
    std::fs::write(&vault_path, tampered).unwrap();
    assert!(matches!(vault.load(), Err(VaultError::Crypto)));

    vault.clear().unwrap();
    assert!(!vault_path.exists());

    // SQLite integrity & activity log redaction check
    let repo = SqliteRepository::open(&tmp.path().join("jabaz.db")).unwrap();
    assert!(repo.check_integrity().unwrap());

    let mut cfg = AppSettings::default();
    cfg.cps_target = 125;
    repo.save_settings(&cfg).unwrap();
    assert_eq!(repo.load_settings().unwrap().cps_target, 125);

    let entry = repo
        .append_activity(
            ActivityCategory::Auth,
            ActivitySeverity::Error,
            "Failed with Bearer secret_token_999999",
            "Callback URL ?code=secretcode123&access_token=secretaccess456",
        )
        .unwrap();
    assert!(!entry.title.contains("secret_token_999999"));
    assert!(!entry.detail.contains("secretcode123"));
    assert!(!entry.detail.contains("secretaccess456"));
}
