//! The command `netex`.

use std::process::ExitCode;

fn main() -> ExitCode {
    netex::cli::main(std::env::args_os())
}
