use std::{env, process::Command};

fn resolver() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rokbattles-dns-resolver"));
    command.env_clear();
    // Keep the child process in the same coverage run without inheriting resolver settings.
    if let Some(profile) = env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile);
    }
    command
}

#[test]
fn invalid_gateway_should_report_the_problem_without_echoing_input() {
    let output =
        resolver().env("GATEWAY", "synthetic-marker").output().expect("resolver should run");

    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("GATEWAY contains an invalid IPv4 address"));
    assert!(!stderr.contains("synthetic-marker"));
}

#[test]
fn startup_should_log_gateway_count_without_addresses_or_secrets() {
    // Fail probe configuration before binding the listener.
    let output = resolver()
        .env("GATEWAY", "93.184.216.34,93.184.216.35")
        .env("DNS_PROBE_SECRET", "synthetic-marker")
        .env("NO_COLOR", "1")
        .output()
        .expect("resolver should run");

    assert!(!output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stdout.contains("gateway_count=2"));
    assert!(stderr.contains("DNS_PROBE_SECRET"));
    for stream in [stdout, stderr] {
        assert!(!stream.contains("93.184.216."));
        assert!(!stream.contains("synthetic-marker"));
    }
}
