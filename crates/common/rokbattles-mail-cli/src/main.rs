#![forbid(unsafe_code)]

//! Argument parsing and error reporting for the mail CLI.
//!
//! Resolves binary defaults into a library Config, then delegates decoding and
//! processing to the library. Successful runs are silent unless a JSON
//! summary is requested. Runtime failures print a diagnostic and exit with status 1.

use std::path::PathBuf;

use clap::{ArgAction, Parser};
use rokbattles_mail_cli::Config;

#[derive(Parser, Debug)]
#[command(name = "rokbattles-mail-cli", version, about = "Decode mail buffers into JSON")]
struct Cli {
    /// Directory that contains the mail binary files.
    #[arg(value_name = "INPUT_DIR")]
    input_dir: PathBuf,

    /// Directory where JSON output files should be written. Defaults to INPUT_DIR.
    #[arg(long, value_name = "OUTPUT_DIR")]
    output_dir: Option<PathBuf>,

    /// Whether to pretty-print the JSON output.
    #[arg(long, default_value_t = true, action = ArgAction::Set, value_name = "BOOL")]
    pretty: bool,

    /// Print a JSON object with the decoded_files count to stdout on success.
    #[arg(long)]
    summary_json: bool,
}

fn main() {
    let Cli { input_dir, output_dir, pretty, summary_json } = Cli::parse();
    let config =
        Config { output_dir: output_dir.unwrap_or_else(|| input_dir.clone()), input_dir, pretty };

    let summary = rokbattles_mail_cli::run(&config).unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(1);
    });
    if summary_json {
        println!("{}", serde_json::json!({ "decoded_files": summary.decoded_files }));
    }
}
