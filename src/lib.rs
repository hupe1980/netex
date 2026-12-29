#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

mod calendar;
mod check;
#[cfg(feature = "cli")]
#[doc(hidden)]
pub mod cli;
mod element;
mod error;
mod kinds;
mod limits;
mod locate;
mod read;
mod refs;
mod report;
mod rule;
mod scan;
mod source;
mod speed;
mod text;
mod time;
mod walk;
mod xml;

use std::path::Path;

pub use calendar::Calendar;
pub use check::{Check, Progress};
pub use element::Element;
pub use error::Error;
pub use kinds::{
    AvailabilityCondition, DayType, DayTypeAssignment, DestinationDisplay, Kind, Line, Location,
    OperatingPeriod, Operator, PassengerStopAssignment, Quay, ScheduledStopPoint, ServiceJourney,
    ServiceJourneyPattern, StopPlace, StopPointInJourneyPattern, StopTime,
};
pub use read::{Read, Reader, read};
pub use report::{Finding, Place, Report, RuleReport};
pub use rule::{Rule, Severity, UnknownRule};
pub use time::{Date, Time};

/// Checks an XML document, a folder including subfolders, or a zip archive, with every rule at its default severity.
///
/// ```no_run
/// let report = netex::check("delivery.zip")?;
/// for rule in &report.rules {
///     for finding in &rule.findings {
///         println!("{}:{} {}: {}", finding.place.document, finding.place.line, rule.rule, finding.message);
///     }
/// }
/// # Ok::<(), netex::Error>(())
/// ```
///
/// # Errors
///
/// When there is no verdict; see [`Check::run`].
pub fn check(path: impl AsRef<Path>) -> Result<Report, Error> {
    Check::new().run(path)
}
