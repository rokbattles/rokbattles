//! Directory-level orchestration for decoding and optional category processing.

use std::fs;

use crate::{Config, MailCliError, RunSummary};

mod decode;
mod paths;
mod process;

use decode::decode_file;
use paths::collect_input_files;

/// Decodes selected input files and writes JSON for recognized mail categories.
///
/// Validates the input directory, creates the output directory, and collects
/// immediate non-JSON files in sorted path order. Each file is read in full and
/// completed before moving to the next. See the [crate documentation](crate)
/// for output naming and selection rules.
///
/// Existing outputs are overwritten. A file's decoded JSON is written before
/// its processor runs, so processing failures leave that decoded output in place.
/// Returns a count of completed inputs only after the entire run succeeds.
///
/// # Errors
///
/// Returns the first directory, read, decode, processor, serialization, or write
/// error. Output naming also fails for filenames that cannot be represented as
/// UTF-8. Earlier writes are retained; later inputs are not attempted.
pub fn run(config: &Config) -> Result<RunSummary, MailCliError> {
    crate::fs_utils::ensure_directory(&config.input_dir)?;

    fs::create_dir_all(&config.output_dir)
        .map_err(|source| MailCliError::Io { source, path: config.output_dir.clone() })?;

    // Collect once so writes into the input directory cannot extend this run.
    let input_files = collect_input_files(&config.input_dir)?;
    let mut decoded_files = 0;

    for input in input_files {
        decode_file(&input, &config.output_dir, config.pretty)?;
        decoded_files += 1;
    }

    Ok(RunSummary { decoded_files })
}

#[cfg(test)]
mod tests {
    use std::{
        fs::{self, File},
        io::Write,
        path::Path,
    };

    use super::*;

    fn write_bytes(path: &Path, bytes: &[u8]) {
        let mut file = File::create(path).expect("create file");
        file.write_all(bytes).expect("write bytes");
    }

    fn native_file(payload: &[u8]) -> Vec<u8> {
        let mut buffer = vec![0xff];
        buffer.extend_from_slice(&0_u64.to_le_bytes());
        buffer.extend_from_slice(payload);
        let checksum =
            buffer.iter().copied().enumerate().fold(0x1505_u64, |hash, (index, byte)| {
                let byte = if (1..9).contains(&index) { 0 } else { byte };
                hash.wrapping_mul(33).wrapping_add(u64::from(byte))
            });
        buffer[1..9].copy_from_slice(&checksum.to_le_bytes());
        buffer
    }

    #[test]
    fn run_decodes_and_writes_pretty_json() {
        let input_dir = tempfile::tempdir().expect("input dir");
        let output_dir = tempfile::tempdir().expect("output dir");
        let input_path = input_dir.path().join("sample.mail");

        let buffer = native_file(&[0x05, 0x04, 0x01, 0, 0, 0, b'a', 0x01, 1, 0xff]);
        write_bytes(&input_path, &buffer);

        let config = Config {
            input_dir: input_dir.path().to_path_buf(),
            output_dir: output_dir.path().to_path_buf(),
            pretty: true,
        };
        let summary = run(&config).unwrap();
        assert_eq!(summary.decoded_files, 1);

        let output_path = output_dir.path().join("sample.mail.json");
        let json = fs::read_to_string(output_path).expect("read output");
        assert_eq!(json, "{\n  \"a\": true\n}");
    }

    #[test]
    fn migrated_mail_only_writes_decoded_json() {
        let input_dir = tempfile::tempdir().expect("input dir");
        let output_dir = tempfile::tempdir().expect("output dir");
        let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../samples");
        let fixtures = [
            ("Rss", "Persistent.Mail.118801516499340535"),
            ("CarriageSentReport", "Persistent.Mail.514413917806539823"),
            ("System", "Persistent.Mail.42958958179098346522"),
            ("GhostCavKillBar", "Persistent.Mail.13411379179417835931"),
            ("System", "Persistent.Mail.49147831179110293022"),
            ("System", "Persistent.Mail.6603502177237171628"),
            ("EventMemberLootReport", "Persistent.Mail.28722408178369207531"),
            ("KillEliteBarReport", "Persistent.Mail.58081597179130534931"),
            ("BarCanyonKillBoss", "Persistent.Mail.83062859177409782917"),
            ("Alliance", "Persistent.Mail.102185423177177256731"),
            ("Alliance", "Persistent.Mail.102185425177177256731"),
            ("Alliance", "Persistent.Mail.102185429177177256731"),
            ("Alliance", "Persistent.Mail.6906962177237730831"),
            ("Alliance", "Persistent.Mail.6906964177237730831"),
        ];
        for (category, name) in fixtures {
            fs::copy(samples.join(category).join(name), input_dir.path().join(name))
                .expect("copy sample");
        }
        let summary = run(&Config {
            input_dir: input_dir.path().to_path_buf(),
            output_dir: output_dir.path().to_path_buf(),
            pretty: true,
        })
        .expect("decode samples");
        assert_eq!(summary.decoded_files, fixtures.len());
        let read = |path: &Path| {
            serde_json::from_slice::<serde_json::Value>(&fs::read(path).unwrap()).unwrap()
        };
        for (category, name) in fixtures {
            assert_eq!(
                read(&output_dir.path().join(format!("{name}.json"))),
                read(&samples.join(category).join(format!("{name}.json")))
            );
            assert!(!output_dir.path().join(format!("{name}-processed.json")).exists());
        }
    }

    #[test]
    fn run_decodes_and_writes_compact_json_when_pretty_is_false() {
        let input_dir = tempfile::tempdir().expect("input dir");
        let output_dir = tempfile::tempdir().expect("output dir");
        let input_path = input_dir.path().join("sample.mail");

        let buffer = native_file(&[0x05, 0x04, 0x01, 0, 0, 0, b'a', 0x01, 1, 0xff]);
        write_bytes(&input_path, &buffer);

        let config = Config {
            input_dir: input_dir.path().to_path_buf(),
            output_dir: output_dir.path().to_path_buf(),
            pretty: false,
        };
        let summary = run(&config).unwrap();
        assert_eq!(summary.decoded_files, 1);

        let output_path = output_dir.path().join("sample.mail.json");
        let json = fs::read_to_string(output_path).expect("read output");
        assert_eq!(json, "{\"a\":true}");
    }

    #[test]
    fn run_rejects_non_directory_input() {
        let temp = tempfile::tempdir().expect("temp dir");
        let file_path = temp.path().join("file.bin");
        write_bytes(&file_path, &[0x01, 1]);

        let config =
            Config { input_dir: file_path, output_dir: temp.path().join("out"), pretty: true };
        let err = run(&config).unwrap_err();
        assert!(matches!(err, MailCliError::InvalidInputDir { .. }));
    }

    #[test]
    fn run_returns_zero_when_input_directory_is_empty() {
        let input_dir = tempfile::tempdir().expect("input dir");
        let output_dir = tempfile::tempdir().expect("output dir");

        let config = Config {
            input_dir: input_dir.path().to_path_buf(),
            output_dir: output_dir.path().to_path_buf(),
            pretty: true,
        };
        let summary = run(&config).unwrap();
        assert_eq!(summary.decoded_files, 0);
    }
}
