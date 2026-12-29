//! The report for people.

use std::fmt::{self, Write};

use crate::{Report, Rule, Severity};

/// Characters that a terminal obeys instead of showing: controls, and those that turn the direction of text.
pub(crate) fn is_hidden(character: char) -> bool {
    character.is_control()
        || matches!(character, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
}

/// Text of the input, with hidden characters written as their numbers.
pub(crate) struct Safe<'a>(pub(crate) &'a str);

impl fmt::Display for Safe<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for character in self.0.chars() {
            if is_hidden(character) {
                write!(f, "{}", character.escape_unicode())?;
            } else {
                f.write_char(character)?;
            }
        }
        Ok(())
    }
}

/// 1234567 as 1,234,567.
pub(crate) fn number(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

fn count(value: u64, word: &str) -> String {
    format!("{} {word}{}", number(value), if value == 1 { "" } else { "s" })
}

#[allow(clippy::cast_precision_loss)]
pub(crate) fn bytes(value: u64) -> String {
    match value {
        0..1_000 => format!("{value} bytes"),
        1_000..1_000_000 => format!("{:.0} kB", value as f64 / 1e3),
        1_000_000..1_000_000_000 => format!("{:.0} MB", value as f64 / 1e6),
        _ => format!("{:.1} GB", value as f64 / 1e9),
    }
}

/// Colours that are readable on dark and on light terminals.
pub(crate) struct Paint(pub(crate) bool);

impl Paint {
    pub(crate) fn severity(&self, severity: Severity, text: &str) -> String {
        self.wrap(
            match severity {
                Severity::Error => "1;31",
                Severity::Warning => "1;33",
                Severity::Note => "1;36",
            },
            text,
        )
    }

    pub(crate) fn bold(&self, text: &str) -> String {
        self.wrap("1", text)
    }

    pub(crate) fn dim(&self, text: &str) -> String {
        self.wrap("2", text)
    }

    pub(crate) fn good(&self, text: &str) -> String {
        self.wrap("1;32", text)
    }

    fn wrap(&self, code: &str, text: &str) -> String {
        if self.0 { format!("\x1b[{code}m{text}\x1b[0m") } else { text.to_owned() }
    }
}

pub(crate) fn write(report: &Report, colour: bool, f: &mut impl Write) -> fmt::Result {
    let paint = Paint(colour);
    for rule in &report.rules {
        let label = format!("{}[{}]", rule.severity, rule.rule);
        write!(f, "{}: {}", paint.severity(rule.severity, &label), paint.bold(rule.rule.title()))?;
        match (rule.allowed, rule.allowed_up_to) {
            (true, Some(most)) => writeln!(f, " (allowed up to {})", number(most))?,
            (true, None) => writeln!(f, " (allowed)")?,
            (false, Some(most)) => {
                writeln!(f, " ({} are more than the {} allowed)", number(rule.count), number(most))?;
            }
            (false, None) => writeln!(f)?,
        }
        for finding in &rule.findings {
            let place = &finding.place;
            write!(f, "  {}", Safe(&place.document))?;
            if place.line > 0 {
                write!(f, ":{}:{}", place.line, place.column)?;
            }
            if let Some(object) = &place.object {
                write!(f, "  {}", paint.dim(&format!("in {}", Safe(object))))?;
            }
            writeln!(f)?;
            if !place.tag.is_empty() {
                writeln!(f, "    {}", Safe(&place.tag))?;
            }
            write!(f, "    {}", Safe(&finding.message))?;
            if finding.occurrences > 1 {
                write!(f, ", {} times", number(finding.occurrences))?;
            }
            writeln!(f)?;
        }
        let shown = rule.findings.len() as u64;
        if rule.count > shown {
            write!(f, "  … {} more", number(rule.count - shown))?;
            if rule.occurrences > rule.count {
                write!(f, ", {} times in all", number(rule.occurrences))?;
            }
            writeln!(f)?;
            // What shares a cause often shares a kind. The findings shown are only the most frequent.
            if let [(first, of_first), more @ ..] = &rule.elements[..]
                && !more.is_empty()
            {
                write!(f, "  {} {}", Safe(first), number(*of_first))?;
                for (name, count) in more.iter().take(4) {
                    write!(f, ", {} {}", Safe(name), number(*count))?;
                }
                if more.len() > 4 {
                    write!(f, ", …")?;
                }
                writeln!(f)?;
            }
        }
        writeln!(f)?;
    }

    let of = |severity| {
        let of = report.rules.iter().filter(|rule| !rule.allowed && rule.severity == severity);
        of.map(|rule| rule.count).sum::<u64>()
    };
    let allowed = report.rules.iter().filter(|rule| rule.allowed).map(|rule| rule.count).sum::<u64>();
    let mut sums = Vec::new();
    for severity in [Severity::Error, Severity::Warning, Severity::Note] {
        if of(severity) > 0 {
            sums.push(count(of(severity), severity.name()));
        }
    }
    if allowed > 0 {
        sums.push(format!("{} allowed", number(allowed)));
    }
    if sums.is_empty() {
        sums.push("nothing found".into());
    }
    let verdict = if report.accepted {
        paint.good("Accepted")
    } else {
        paint.severity(Severity::Error, "Not accepted")
    };
    writeln!(f, "{verdict}: {}", sums.join(", "))?;
    writeln!(
        f,
        "{}, {}, {}, {}",
        count(report.documents, "document"),
        bytes(report.bytes),
        count(report.objects, "object"),
        count(report.references, "reference"),
    )?;
    if report.rules.iter().any(|rule| rule.rule == Rule::Unreadable) {
        let text = "Some documents could not be read to the end. Their remaining objects are unknown, so some missing \
                    references may be false.";
        writeln!(f, "{text}")?;
    }
    if report.unchecked_references > 0 {
        writeln!(
            f,
            "{} to passing times, calls or notice assignments of other documents not checked",
            count(report.unchecked_references, "reference")
        )?;
    }
    if let Some((first, more)) = report.left_out.split_first() {
        write!(f, "Left out: {}", Safe(first))?;
        if !more.is_empty() {
            write!(f, " and {}", count(more.len() as u64, "other file"))?;
        }
        writeln!(f)?;
    }
    if let Some(rule) = report.rules.first() {
        writeln!(
            f,
            "{}",
            paint.dim(&format!("Why it matters and how to fix it: netex explain {}", rule.rule))
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_sizes_are_easy_to_read() {
        assert_eq!(
            [number(0), number(999), number(1_000), number(1_234_567)],
            ["0", "999", "1,000", "1,234,567"]
        );
        assert_eq!([bytes(12), bytes(88_677_965), bytes(77_872_913_392)], ["12 bytes", "89 MB", "77.9 GB"]);
        assert_eq!([count(1, "note"), count(2, "note")], ["1 note", "2 notes"]);
    }

    #[test]
    fn hidden_characters_are_shown() {
        assert_eq!(Safe("a\u{1b}[2J\n\u{202E}é").to_string(), "a\\u{1b}[2J\\u{a}\\u{202e}é");
    }
}
