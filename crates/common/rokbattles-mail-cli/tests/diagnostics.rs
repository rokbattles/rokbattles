//! Runtime diagnostics from the compiled mail CLI.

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
