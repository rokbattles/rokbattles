//! Output and diagnostics from the compiled mail CLI.

use std::{fs, process::Command};

#[test]
fn reports_duplicate_key_once_without_printing_its_value() {
    let input = tempfile::tempdir().expect("input directory");
    let path = input.path().join("case.mail");
    // Synthetic file with a valid header and two entries sharing the same key.
    let file = b"\xff\x8c\x42\x91\xd2\xf0\xe3\x1a\xb7\x05\
                 \x04\x0b\0\0\0private-key\x01\x01\
                 \x04\x0b\0\0\0private-key\x01\x01\xff";
    fs::write(&path, file).expect("write fixture");

    let output = Command::new(env!("CARGO_BIN_EXE_rokbattles-mail-cli"))
        .arg(input.path())
        .output()
        .expect("run mail CLI");

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).expect("UTF-8 diagnostic"),
        format!(
            "decode failed for {}: table at offset 9 contains a duplicate key\n",
            path.display()
        )
    );
    assert!(!input.path().join("case.mail.json").exists());
}

// Synthetic native table with a valid header, decoding to {"a":true}.
const SIMPLE_MAIL: &[u8] = b"\xff\x50\x5c\xbb\x2f\x27\x2a\x68\xeb\x05\x04\x01\0\0\0a\x01\x01\xff";

#[test]
fn defaults_to_silent_pretty_output_beside_the_input() {
    let input = tempfile::tempdir().unwrap();
    fs::write(input.path().join("case.mail"), SIMPLE_MAIL).unwrap();

    let output =
        Command::new(env!("CARGO_BIN_EXE_rokbattles-mail-cli")).arg(input.path()).output().unwrap();

    assert!(output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());
    assert_eq!(
        fs::read_to_string(input.path().join("case.mail.json")).unwrap(),
        "{\n  \"a\": true\n}"
    );
}

#[test]
fn processing_failure_keeps_compact_outputs_and_stops_before_later_files() {
    let input = tempfile::tempdir().unwrap();
    let dest = input.path().join("new output");
    let incomplete = input.path().join("b.mail");
    // A recognized Battle table without the required metadata.
    let battle =
        b"\xff\x78\xba\x1e\x04\x41\xb5\x32\xf5\x05\x04\x04\0\0\0type\x04\x06\0\0\0Battle\xff";
    fs::write(input.path().join("c.mail"), SIMPLE_MAIL).unwrap();
    fs::write(&incomplete, battle).unwrap();
    fs::write(input.path().join("a.mail"), SIMPLE_MAIL).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_rokbattles-mail-cli"))
        .arg(input.path())
        .arg("--output-dir")
        .arg(&dest)
        .args(["--pretty", "false"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.starts_with(&format!("processing failed for {}: ", incomplete.display())),
        "{stderr}"
    );
    assert_eq!(fs::read_to_string(dest.join("a.mail.json")).unwrap(), r#"{"a":true}"#);
    assert_eq!(fs::read_to_string(dest.join("b.mail.json")).unwrap(), r#"{"type":"Battle"}"#);
    assert!(!dest.join("b.mail-processed.json").exists());
    assert!(!dest.join("c.mail.json").exists());
    assert!(!input.path().join("a.mail.json").exists());
}

#[test]
fn rejects_invalid_pretty_value_before_creating_output() {
    let input = tempfile::tempdir().unwrap();
    let dest = input.path().join("out");
    let output = Command::new(env!("CARGO_BIN_EXE_rokbattles-mail-cli"))
        .arg(input.path())
        .arg("--output-dir")
        .arg(&dest)
        .args(["--pretty", "sometimes"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("--pretty") && stderr.contains("sometimes"), "{stderr}");
    assert!(!dest.exists());
}

#[test]
fn failed_write_identifies_the_destination_and_preserves_the_input() {
    let input = tempfile::tempdir().unwrap();
    let source = input.path().join("case.mail");
    let destination = input.path().join("case.mail.json");
    fs::write(&source, SIMPLE_MAIL).unwrap();
    fs::create_dir(&destination).unwrap();

    let output =
        Command::new(env!("CARGO_BIN_EXE_rokbattles-mail-cli")).arg(input.path()).output().unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.starts_with(&format!("I/O error for {}: ", destination.display())), "{stderr}");
    assert!(destination.is_dir());
    assert_eq!(fs::read(source).unwrap(), SIMPLE_MAIL);
}

#[test]
fn summary_counts_only_completed_inputs_on_successful_runs() {
    let input = tempfile::tempdir().unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_rokbattles-mail-cli"))
            .arg(input.path())
            .arg("--summary-json")
            .output()
            .unwrap()
    };
    fs::write(input.path().join("skip.json"), "{}").unwrap();
    fs::create_dir(input.path().join("nested")).unwrap();
    let empty = run();
    assert!(empty.status.success(), "{empty:?}");
    assert_eq!(empty.stdout, b"{\"decoded_files\":0}\n");

    for name in ["a.mail", "b.mail"] {
        fs::write(input.path().join(name), SIMPLE_MAIL).unwrap();
    }
    // Rerunning in place should leave the count unchanged.
    for _ in 0..2 {
        let output = run();
        assert!(output.status.success(), "{output:?}");
        assert!(output.stderr.is_empty());
        assert_eq!(output.stdout, b"{\"decoded_files\":2}\n");
    }

    fs::write(input.path().join("c.mail"), []).unwrap();
    let failed = run();
    assert_eq!(failed.status.code(), Some(1));
    assert!(failed.stdout.is_empty());
    assert!(!failed.stderr.is_empty());
}
