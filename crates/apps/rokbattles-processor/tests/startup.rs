use std::process::Command;

fn check_failure(uri: &str, concurrency: &str, expected: &str) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rokbattles-processor"));
    command.env_clear();
    // Keep the child isolated while routing its coverage to the test runner.
    if let Some(path) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", path);
    }
    let output = command
        .env("MONGODB_URI", uri)
        .env("PROCESSOR_CONCURRENCY", concurrency)
        .env("PROCESSOR_BATCH_SIZE", "1")
        .env("PROCESSOR_CPU_CONCURRENCY", "1")
        .env("PROCESSOR_IDLE_SLEEP_SECS", "1")
        .env("RUST_LOG", "off")
        .output()
        .expect("launch processor");
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(String::from_utf8(output.stderr).expect("UTF-8 diagnostic").trim(), expected);
}

#[test]
fn invalid_setting_reports_only_the_key() {
    check_failure(
        "mongodb://127.0.0.1/",
        "private-value",
        "processor failed: invalid value for PROCESSOR_CONCURRENCY",
    );
}

#[test]
fn malformed_uri_omits_driver_diagnostics() {
    check_failure(
        "invalid://private-value",
        "1",
        "processor failed: invalid MongoDB options, check MONGODB_URI",
    );
}

#[test]
fn missing_database_reports_the_required_setting() {
    check_failure(
        "mongodb://127.0.0.1/",
        "1",
        "processor failed: MONGODB_URI must include a default database",
    );
}
