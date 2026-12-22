use std::{net::TcpListener, process::Command};

#[test]
fn failed_index_setup_keeps_connection_details_out_of_process_output() {
    // Hold the port without answering the driver's handshake.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let address = listener.local_addr().expect("listener address");
    let uri = format!(
        "mongodb://{address}/synthetic_database?serverSelectionTimeoutMS=100&connectTimeoutMS=50"
    );
    let output = Command::new(env!("CARGO_BIN_EXE_rokbattles-jobs"))
        .env_clear()
        .env("MONGODB_URI", uri)
        .env("RUST_LOG", "rokbattles_jobs=debug")
        .output()
        .expect("run jobs binary");

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("MongoDB server selection failed"), "{stderr}");
    for stream in [&output.stdout, &output.stderr] {
        let text = String::from_utf8_lossy(stream);
        assert!(!text.contains("synthetic_database"));
        assert!(!text.contains("127.0.0.1"));
    }
}
