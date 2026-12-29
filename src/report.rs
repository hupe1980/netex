//! The report of a check.

use std::fmt::{self, Write as _};

use crate::{Rule, Severity};

/// The result of a check.
///
/// The same delivery always gives the same report, whatever the number of threads. [`Display`](fmt::Display) writes
/// it for people, [`Report::to_json`] for machines.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct Report {
    /// Whether the delivery has no errors, apart from allowed ones.
    pub accepted: bool,
    /// Documents read to the end.
    pub documents: u64,
    /// Bytes of XML read.
    pub bytes: u64,
    /// Elements with an identifier.
    pub objects: u64,
    /// References to objects.
    pub references: u64,
    /// Files that were skipped because they are not documents: other types, links, companions added by macOS.
    pub left_out: Vec<String>,
    /// References that were not checked: those to passing times, calls and notice assignments in other documents. These
    /// kinds are only checked within a document.
    pub unchecked_references: u64,
    /// The rules with findings, the most severe first.
    pub rules: Vec<RuleReport>,
}

/// The findings of one rule.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct RuleReport {
    /// The rule.
    pub rule: Rule,
    /// Its severity in this check.
    pub severity: Severity,
    /// Whether the check accepts it because it was told to. Then it does not affect the verdict, whatever its severity.
    pub allowed: bool,
    /// How many findings were allowed, if a number was given.
    pub allowed_up_to: Option<u64>,
    /// How many distinct findings there are. All references to the same missing object are one finding, and so are all
    /// journeys between the same two stops.
    pub count: u64,
    /// How often they occur in total.
    pub occurrences: u64,
    /// For the rules about references: how many findings each kind of reference has, such as `QuayRef`, the most
    /// frequent first.
    pub elements: Vec<(String, u64)>,
    /// The most frequent findings, up to the number set with [`Check::examples`](crate::Check::examples).
    pub findings: Vec<Finding>,
}

/// One problem in the delivery.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Finding {
    /// What is wrong here, including the values.
    pub message: String,
    /// How often it occurs: how many references to the same object, or how many journeys between the same stops.
    pub occurrences: u64,
    /// Where it occurs first.
    pub place: Place,
}

/// A place in a delivery.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Place {
    /// The name of the document inside the delivery.
    pub document: String,
    /// The line, from 1; 0 if the place could not be found again.
    pub line: u64,
    /// The column in characters, from 1.
    pub column: u64,
    /// The start tag there, shortened if it is long; empty if there is none.
    pub tag: String,
    /// Kind and identifier of the innermost object around the place.
    pub object: Option<String>,
}

impl Report {
    /// The report as JSON, as `schema/report.schema.json` describes it.
    ///
    /// ```no_run
    /// std::fs::write("report.json", netex::check("delivery.zip")?.to_json())?;
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn to_json(&self) -> String {
        let mut json = Json::default();
        json.object(|json| {
            json.field("format", |json| json.number(1));
            json.field("accepted", |json| json.boolean(self.accepted));
            json.field("documents", |json| json.number(self.documents));
            json.field("bytes", |json| json.number(self.bytes));
            json.field("objects", |json| json.number(self.objects));
            json.field("references", |json| json.number(self.references));
            json.field("unchecked_references", |json| json.number(self.unchecked_references));
            json.field("left_out", |json| json.array(&self.left_out, |json, name| json.string(name)));
            json.field("rules", |json| json.array(&self.rules, |json, rule| rule.json(json)));
        });
        json.out.push('\n');
        json.out
    }
}

impl RuleReport {
    fn json(&self, json: &mut Json) {
        json.object(|json| {
            json.field("rule", |json| json.string(self.rule.name()));
            json.field("severity", |json| json.string(self.severity.name()));
            json.field("allowed", |json| json.boolean(self.allowed));
            json.field("allowed_up_to", |json| match self.allowed_up_to {
                Some(count) => json.number(count),
                None => json.out.push_str("null"),
            });
            json.field("title", |json| json.string(self.rule.title()));
            json.field("count", |json| json.number(self.count));
            json.field("occurrences", |json| json.number(self.occurrences));
            json.field("elements", |json| {
                json.object(|json| {
                    for (name, count) in &self.elements {
                        json.field(name, |json| json.number(*count));
                    }
                });
            });
            json.field("findings", |json| json.array(&self.findings, |json, finding| finding.json(json)));
        });
    }
}

impl Finding {
    fn json(&self, json: &mut Json) {
        json.object(|json| {
            json.field("message", |json| json.string(&self.message));
            json.field("occurrences", |json| json.number(self.occurrences));
            json.field("document", |json| json.string(&self.place.document));
            json.field("line", |json| json.number(self.place.line));
            json.field("column", |json| json.number(self.place.column));
            json.field("tag", |json| json.string(&self.place.tag));
            json.field("object", |json| match &self.place.object {
                Some(object) => json.string(object),
                None => json.out.push_str("null"),
            });
        });
    }
}

/// Just enough to write a report.
#[derive(Default)]
struct Json {
    out: String,
}

impl Json {
    fn object(&mut self, fields: impl FnOnce(&mut Self)) {
        self.out.push('{');
        fields(self);
        self.out.push('}');
    }

    fn field(&mut self, name: &str, value: impl FnOnce(&mut Self)) {
        if !self.out.ends_with('{') {
            self.out.push(',');
        }
        self.string(name);
        self.out.push(':');
        value(self);
    }

    fn array<T>(&mut self, items: &[T], mut each: impl FnMut(&mut Self, &T)) {
        self.out.push('[');
        for (index, item) in items.iter().enumerate() {
            if index > 0 {
                self.out.push(',');
            }
            each(self, item);
        }
        self.out.push(']');
    }

    fn number(&mut self, value: u64) {
        let _ = write!(self.out, "{value}");
    }

    fn boolean(&mut self, value: bool) {
        self.out.push_str(if value { "true" } else { "false" });
    }

    fn string(&mut self, text: &str) {
        self.out.push('"');
        for character in text.chars() {
            match character {
                '"' => self.out.push_str("\\\""),
                '\\' => self.out.push_str("\\\\"),
                '\n' => self.out.push_str("\\n"),
                // A terminal may show the report, so what controls one is written as its number too.
                character if crate::text::is_hidden(character) => {
                    let mut units = [0; 2];
                    for unit in character.encode_utf16(&mut units) {
                        let _ = write!(self.out, "\\u{unit:04x}");
                    }
                }
                character => self.out.push(character),
            }
        }
        self.out.push('"');
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        crate::text::write(self, false, f)
    }
}
