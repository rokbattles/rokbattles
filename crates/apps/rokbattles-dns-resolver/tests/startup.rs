use std::process::Command;

#[test]
fn invalid_gateway_should_report_the_problem_without_echoing_input() {
    let output = Command::new(env!("CARGO_BIN_EXE_rokbattles-dns-resolver"))
        .env_clear()
        .env("GATEWAY", "synthetic-marker")
        .output()
        .expect("resolver should run");

    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("GATEWAY contains an invalid IPv4 address"));
    assert!(!stderr.contains("synthetic-marker"));
}
