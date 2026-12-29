//! The rules.

use std::{fmt, str::FromStr};

/// The weight of a finding. Only errors keep a delivery from being accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Worth knowing, often correct as it is.
    Note,
    /// Violates the standard or is probably wrong, but the data can be used.
    Warning,
    /// The data is wrong or cannot be used.
    Error,
}

impl Severity {
    /// `error`, `warning` or `note`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Note => "note",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.name())
    }
}

macro_rules! rules {
    ($($(#[$doc:meta])* $variant:ident { $name:literal, $severity:ident, $title:literal, $explanation:literal, $source:literal })*) => {
        /// A rule of the check.
        ///
        /// ```
        /// use netex::{Rule, Severity};
        ///
        /// let rule: Rule = "ref-missing".parse()?;
        /// assert_eq!(rule, Rule::RefMissing);
        /// assert_eq!(rule.severity(), Severity::Error);
        /// println!("{}\n\nSource: {}", rule.explanation(), rule.source());
        /// # Ok::<(), netex::UnknownRule>(())
        /// ```
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[non_exhaustive]
        pub enum Rule { $($(#[$doc])* $variant),* }

        impl Rule {
            /// All rules.
            pub const ALL: &[Rule] = &[$(Rule::$variant),*];

            /// The stable name, as used on the command line and in reports.
            pub fn name(self) -> &'static str {
                match self { $(Self::$variant => $name),* }
            }

            /// The severity unless [`Check::allow`](crate::Check::allow) or [`Check::deny`](crate::Check::deny) say otherwise.
            pub fn severity(self) -> Severity {
                match self { $(Self::$variant => Severity::$severity),* }
            }

            /// What is wrong, in one sentence.
            pub fn title(self) -> &'static str {
                match self { $(Self::$variant => $title),* }
            }

            /// Why it matters and how to fix it.
            pub fn explanation(self) -> &'static str {
                match self { $(Self::$variant => $explanation),* }
            }

            /// Where the standard says so.
            pub fn source(self) -> &'static str {
                match self { $(Self::$variant => $source),* }
            }
        }
    };
}

rules! {
    /// A document that could not be read to the end.
    Unreadable {
        "unreadable", Error,
        "A document could not be read to the end",
        "Nothing after this place was checked. Objects defined there are unknown, so other documents may appear \
         to have missing references. Fix this first, then check again.\n\nA document must be well-formed XML in \
         UTF-8 with the root element PublicationDelivery. Document type declarations are refused: NeTEx does not \
         use them, and they are a common way to attack XML parsers. The limits on size and depth are far above \
         what real deliveries need.\n\nThis rule cannot be allowed: a delivery that was not read completely \
         cannot be accepted.",
        "XML 1.0; NeTEx schema, NeTEx_publication.xsd, element PublicationDelivery"
    }
    /// A reference with `version` to an object that is nowhere in the delivery.
    RefMissing {
        "ref-missing", Error,
        "A reference points to an object that is not in the delivery",
        "Anyone who imports the delivery finds a gap here: a journey without its stop, or a line without its \
         operator.\n\nFix: add the object or correct the identifier. If the object is deliberately kept outside \
         the delivery, use `versionRef` instead of `version`.",
        "NeTEx schema, NeTEx_publication.xsd: key references over `ref` and `version`; \
         netex_relationship_support.xsd: `versionRef` is for external references"
    }
    /// A reference to a version of an object that the delivery does not contain.
    RefVersion {
        "ref-version", Error,
        "A reference points to a version that is not in the delivery",
        "The object exists, but only in other versions. A strict importer finds nothing, and a lenient one may \
         use outdated data.\n\nFix: refer to the version that is delivered. The usual cause is an object that got \
         a new version while its references kept the old one.",
        "NeTEx schema, NeTEx_publication.xsd: key references over `ref` and `version`"
    }
    /// A reference with `version` to an object in another document.
    RefOutside {
        "ref-outside", Warning,
        "A reference with `version` points to another document",
        "The object exists, so no data is missing. But `version` promises that the object is in the same \
         document, and a schema validator rejects the document because of it.\n\nFix: use `versionRef` instead of \
         `version` for objects in other documents.",
        "NeTEx schema, NeTEx_publication.xsd: key references apply within one document; \
         netex_relationship_support.xsd: `versionRef` is for external references"
    }
    /// An external reference that the delivery does not resolve.
    RefExternal {
        "ref-external", Note,
        "An external reference points to an object outside the delivery",
        "This is allowed. A reference without `version` may point elsewhere, such as to a national stop register \
         or to the other journey of a connection. Anyone who imports the delivery needs that other source \
         too.\n\nCheck whether the listed objects should have been part of the delivery. For VDV 462, turn this \
         into an error with `--deny ref-external`: that profile requires `version` on every reference.",
        "NeTEx schema, netex_relationship_support.xsd: `versionRef` is for external references; VDV 462 \
         (05/2020), 6.1"
    }
    /// An object that is defined twice in one document.
    IdDuplicate {
        "id-duplicate", Error,
        "An object is defined twice in one document",
        "Two objects of the same kind share an identifier and a version, and also `order` if they have one. An \
         importer keeps one of them, and nothing says which.\n\nFix: remove one if they are identical. Otherwise \
         give each its own identifier or version.",
        "NeTEx schema, NeTEx_publication.xsd: unique constraints over `id` and `version` per kind of object, up \
         to NeTEx 1.3 also over `order`"
    }
    /// A date, time or number that is none.
    ValueInvalid {
        "value-invalid", Error,
        "A date, time or number cannot be read",
        "The value is not written as the standard demands, so an importer rejects it or guesses. Checked are \
         FromDate, ToDate, ValidDayBits, the times and day offsets of stops, Longitude and Latitude.\n\nFix: \
         write dates as 2027-01-31, times as 08:30:00, and decimals with a point. Hours end at 24:00:00; ten \
         past one on the next day is 01:10:00 with a day offset of 1, not 25:10:00.",
        "NeTEx schema: xsd:date, xsd:dateTime, xsd:time, DayOffsetType, LongitudeType, LatitudeType"
    }
    /// Day bits that do not match their period.
    DaysLength {
        "days-length", Warning,
        "The number of day bits does not match the period",
        "ValidDayBits holds one bit for each day from FromDate to ToDate, both included. The standard treats a \
         day without a bit as active, so with too few bits, journeys run on days nobody planned. Bits beyond the \
         period have no effect.\n\nFix: write exactly one bit per day. If you are off by one, ToDate was probably \
         meant to be excluded.",
        "NeTEx schema, netex_serviceCalendar_version.xsd and netex_availabilityCondition_version.xsd: \
         ValidDayBits, ToDate"
    }
    /// Day bits without an active day.
    DaysNone {
        "days-none", Warning,
        "The day bits contain no active day",
        "Every bit is 0, so journeys that depend on this period never run.\n\nFix: correct the bits, or remove \
         the period and the journeys that use it.",
        "NeTEx schema, netex_serviceCalendar_version.xsd: ValidDayBits"
    }
    /// A period that ends before it begins.
    DatesReversed {
        "dates-reversed", Error,
        "A period ends before it begins",
        "The period contains no day at all, so whatever depends on it is never valid.\n\nFix: swap or correct \
         FromDate and ToDate.",
        "NeTEx schema, netex_serviceCalendar_version.xsd: FromDate is the start, ToDate the end, included"
    }
    /// A journey that goes back in time.
    TimeBackwards {
        "time-backwards", Error,
        "A journey goes back in time",
        "The vehicle would leave a stop before arriving there, or reach the next stop more than an hour before \
         leaving the last one. Journey planners drop such journeys or show nonsense.\n\nFix: after midnight, set \
         ArrivalDayOffset and DepartureDayOffset (DayOffset in calls). Without them, a time belongs to the first \
         day. Otherwise correct the times. Only the first problem in each journey is shown.",
        "NeTEx schema, netex_passingTimes_version.xsd: ArrivalDayOffset, DepartureDayOffset, by default 0"
    }
    /// A journey that goes back by up to an hour between two stops.
    TimeZone {
        "time-zone", Warning,
        "A journey goes back by up to an hour between two stops",
        "This is correct when a journey crosses into another time zone and the times are local: a train leaves \
         Lille at 13:28 and stops in Ashford at 13:15. Everywhere else, one of the times is wrong.\n\nFix: \
         correct the times of journeys that stay in one time zone. If none of yours crosses a border between \
         zones, turn this into an error with `--deny time-zone`.",
        "NeTEx schema, netex_versionFrame_version.xsd: DefaultLocale gives the time zone where an element gives \
         none"
    }
    /// Two stops of a journey that are too far apart for the time between them.
    TooFast {
        "too-fast", Warning,
        "A journey is faster than any vehicle",
        "Between two stops, the journey would have to go faster than 400 km/h in a straight line, or 1,200 km/h if \
         the document has air transport. Usually one of the two positions is wrong: swapped digits, a \
         placeholder, or a stop of the same name elsewhere. Passengers are then sent to the wrong place. \
         Otherwise the times are wrong.\n\nFix: look at both stops on a map and correct the one that is off. \
         A stop that appears in several findings is probably the wrong one.\n\nThe check allows a minute for \
         rounded times, ten minutes if both times are the same, as services on demand have them, and an hour for \
         each time zone to the west. It needs the positions of both stops, from \
         ScheduledStopPoint or from the assigned StopPlace or Quay, in the same document or in one without \
         journeys. If a stop has several positions, the nearest counts.",
        "From experience; the NeTEx schema gives Location its meaning in netex_location_types.xsd"
    }
    /// A position that is incomplete, cannot exist, or is 0, 0.
    LocationInvalid {
        "location-invalid", Error,
        "A position is incomplete, outside the valid range, or at 0, 0",
        "Latitude runs from -90 to 90 and longitude from -180 to 180. The position 0, 0 is in the sea off West \
         Africa and almost always means that no position was set.\n\nFix: correct the position, or leave out \
         Location if it is unknown.",
        "NeTEx schema, netex_location_types.xsd: LatitudeType, LongitudeType; 0, 0 from experience"
    }
}

impl Rule {
    pub(crate) fn index(self) -> usize {
        self as usize
    }
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.name())
    }
}

impl FromStr for Rule {
    type Err = UnknownRule;

    fn from_str(name: &str) -> Result<Self, UnknownRule> {
        Self::ALL
            .iter()
            .copied()
            .find(|rule| rule.name() == name)
            .ok_or_else(|| UnknownRule { name: name.to_owned() })
    }
}

/// A name that is not a rule. The message suggests the closest one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownRule {
    name: String,
}

impl fmt::Display for UnknownRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "there is no rule {:?}", self.name)?;
        let closest = Rule::ALL.iter().map(|rule| (distance(&self.name, rule.name()), rule)).min();
        match closest {
            Some((distance, rule)) if distance <= 3 => write!(f, "; did you mean {rule}?"),
            _ => {
                let names: Vec<_> = Rule::ALL.iter().map(|rule| rule.name()).collect();
                write!(f, "; the rules are {}", names.join(", "))
            }
        }
    }
}

impl std::error::Error for UnknownRule {}

/// Letters to add, remove or replace to turn `a` into `b`. Names of the user are cut, so the work is bounded.
fn distance(a: &str, b: &str) -> usize {
    let mut row: Vec<usize> = (0..=b.chars().count()).collect();
    for (i, x) in a.chars().take(64).enumerate() {
        let mut diagonal = i;
        let mut left = i + 1;
        if let Some(first) = row.first_mut() {
            *first = left;
        }
        for (cell, y) in row.iter_mut().skip(1).zip(b.chars()) {
            let above = *cell;
            left = (diagonal + usize::from(x != y)).min(above + 1).min(left + 1);
            *cell = left;
            diagonal = above;
        }
    }
    row.last().copied().unwrap_or_default()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn every_rule_is_complete() {
        for (index, rule) in Rule::ALL.iter().enumerate() {
            assert_eq!(rule.index(), index);
            assert_eq!(rule.name().parse(), Ok(*rule));
            assert!(rule.explanation().len() > 80 && rule.source().contains("schema"), "{rule}");
            assert!(!rule.title().ends_with('.'), "{rule}");
        }
    }

    #[test]
    fn a_wrong_name_gets_the_closest_one() {
        let message = |name: &str| name.parse::<Rule>().unwrap_err().to_string();
        assert_eq!(message("ref-mising"), "there is no rule \"ref-mising\"; did you mean ref-missing?");
        assert!(message("nonsense").contains("the rules are unreadable, ref-missing"));
        assert_eq!(distance("", "abc"), 3);
        assert_eq!(distance("abc", "abc"), 0);
    }
}
