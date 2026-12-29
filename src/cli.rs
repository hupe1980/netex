//! The command, as a function so that the Python package can bring it along.

use std::{
    ffi::OsString,
    io::{self, IsTerminal, Write},
    ops::ControlFlow,
    path::PathBuf,
    process::ExitCode,
    time::Instant,
};

use clap::{Parser, Subcommand, ValueEnum};

use crate::{
    Check, Rule,
    text::{self, Paint, Safe, number},
};

/// Fast NeTEx validator: finds what is wrong in a delivery, down to the line
#[derive(Parser)]
#[command(name = "netex", version, propagate_version = false, arg_required_else_help = true)]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check a document, a folder or a zip archive
    #[command(after_help = "Exit status: 0 accepted, 1 not accepted, 2 no verdict.\n\n\
        Examples:\n  \
        netex check delivery.zip\n  \
        netex check delivery.zip --allow id-duplicate --deny ref-outside\n  \
        netex check delivery.zip --allow ref-missing=120\n  \
        netex check delivery.zip --format json > report.json")]
    Check {
        /// The delivery: an XML document, a folder or a zip archive
        path: PathBuf,
        /// Report a rule but accept its findings, or up to COUNT of them and no more (can be repeated)
        #[arg(long, value_name = "RULE[=COUNT]", value_delimiter = ',', value_parser = allowance)]
        allow: Vec<Allowance>,
        /// Treat a rule as an error (can be repeated)
        #[arg(long, value_name = "RULE", value_delimiter = ',')]
        deny: Vec<Rule>,
        /// Findings to show per rule; all are counted
        #[arg(long, value_name = "N", default_value_t = 5)]
        examples: usize,
        /// Format of the report
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
        /// Threads to use; 0 means one per core
        #[arg(long, value_name = "N", default_value_t = 0)]
        threads: usize,
    },
    /// List the rules
    Rules,
    /// Explain a rule: why it matters, how to fix it, and its source in the standard
    Explain {
        /// The rule
        rule: Rule,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Format {
    /// For people
    Text,
    /// For machines, described by a JSON schema
    Json,
}

/// A rule, and how many findings of it are accepted if not all.
pub type Allowance = (Rule, Option<u64>);

/// Reads `id-duplicate` or `id-duplicate=12`.
pub fn allowance(text: &str) -> Result<Allowance, String> {
    let (rule, most) = text.split_once('=').map_or((text, None), |(rule, most)| (rule, Some(most)));
    let rule = rule.trim().parse::<Rule>().map_err(|error| error.to_string())?;
    let most =
        most.map(|most| most.trim().parse().map_err(|_| format!("{most:?} is not a number of findings")));
    Ok((rule, most.transpose()?))
}

/// Runs the command.
pub fn main(arguments: impl IntoIterator<Item = OsString>) -> ExitCode {
    ExitCode::from(run(arguments))
}

/// Runs the command and gives its exit status.
pub fn run(arguments: impl IntoIterator<Item = OsString>) -> u8 {
    let arguments = match Arguments::try_parse_from(arguments) {
        Ok(arguments) => arguments,
        Err(error) => {
            let _ = error.print();
            return if error.use_stderr() { 2 } else { 0 };
        }
    };
    let colour =
        io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty());
    let (output, status) = match arguments.command {
        Command::Check { path, allow, deny, examples, format, threads } => {
            let started = Instant::now();
            let show = format == Format::Text && io::stderr().is_terminal();
            let mut check = Check::new().examples(examples).threads(threads).on_progress(|progress| {
                if show && started.elapsed().as_millis() > 500 {
                    let (documents, of) = (number(progress.documents), number(progress.of));
                    let _ = write!(io::stderr(), "\r\x1b[K{documents} of {of} documents read");
                }
                ControlFlow::Continue(())
            });
            for (rule, most) in allow {
                check = match most {
                    Some(most) => check.allow_up_to(rule, most),
                    None => check.allow(rule),
                };
            }
            for rule in deny {
                check = check.deny(rule);
            }
            let result = check.run(&path);
            if show {
                let _ = write!(io::stderr(), "\r\x1b[K");
            }
            match result {
                Ok(report) => {
                    let output = if format == Format::Json {
                        report.to_json()
                    } else {
                        let mut output = String::new();
                        let _ = text::write(&report, colour, &mut output);
                        output
                    };
                    (output, u8::from(!report.accepted))
                }
                Err(error) => {
                    let _ = writeln!(io::stderr(), "netex: {}", Safe(&error.to_string()));
                    return 2;
                }
            }
        }
        Command::Rules => {
            let paint = Paint(colour);
            let line = |rule: &Rule| {
                let severity = paint.severity(rule.severity(), &format!("{:<8}", rule.severity()));
                format!("{} {severity} {}\n", paint.bold(&format!("{rule:<17}")), rule.title())
            };
            (Rule::ALL.iter().map(line).collect(), 0)
        }
        Command::Explain { rule } => {
            let paint = Paint(colour);
            let label = paint.severity(rule.severity(), &format!("{}[{rule}]", rule.severity()));
            let title = paint.bold(rule.title());
            (format!("{label}: {title}\n\n{}\n\nSource: {}\n", rule.explanation(), rule.source()), 0)
        }
    };
    let mut out = io::stdout().lock();
    match out.write_all(output.as_bytes()).and_then(|()| out.flush()) {
        // The reader has seen enough, as `head` does. The verdict stands.
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
            let _ = writeln!(io::stderr(), "netex: the report could not be written: {error}");
            2
        }
        _ => status,
    }
}
