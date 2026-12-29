//! The days on which journeys run.

use std::{collections::HashMap, fmt, path::Path, sync::Arc};

use crate::{
    Error,
    element::Element,
    kinds::{AvailabilityCondition, DayType, DayTypeAssignment, ServiceJourney},
    limits,
    read::Read,
    time::{Date, day_bits},
    xml::shorten,
};

/// The days on which the journeys of a delivery run.
///
/// ```no_run
/// use netex::{Calendar, Date, ServiceJourney};
///
/// let calendar = Calendar::read("delivery.zip")?;
/// let day: Date = "2027-01-11".parse()?;
/// for journey in netex::read::<ServiceJourney>("delivery.zip")? {
///     let journey = journey?;
///     if calendar.runs(&journey, day)? {
///         println!("{:?}", journey.id());
///     }
/// }
/// # Ok::<(), netex::Error>(())
/// ```
///
/// A journey runs on the days of all its day types. If it has availability conditions as well, they restrict these days;
/// if it has only conditions, their days count. A `DatedServiceJourney` adds its operating day.
///
/// A day type has the days of its assignments, applied by their `order`, and without one those that remove days last.
/// `DaysOfWeek` restricts periods that have no day bits. If the assignments add no days of their own, `DaysOfWeek` gives
/// the days, within the validity of the day type.
///
/// What cannot be known for certain is an [`Error::NoDays`], such as days that depend on holidays. The validity of lines
/// and frames is not applied.
#[derive(Clone, Default)]
pub struct Calendar {
    day_types: Index<Result<Days, String>>,
    conditions: Index<Result<Condition, String>>,
    /// Days added by dated journeys.
    dated: Index<Result<Days, String>>,
}

impl fmt::Debug for Calendar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Calendar")
            .field("day_types", &self.day_types.0.len())
            .field("conditions", &self.conditions.0.len())
            .finish_non_exhaustive()
    }
}

impl Calendar {
    /// Reads the calendar of a delivery: an XML document, a folder including subfolders, or a zip archive.
    ///
    /// # Errors
    ///
    /// When the delivery or one of its documents cannot be read.
    pub fn read(path: impl AsRef<Path>) -> Result<Self, Error> {
        let mut parts = Parts::default();
        let kinds = [
            "DayType",
            "DayTypeAssignment",
            "OperatingPeriod",
            "UicOperatingPeriod",
            "OperatingDay",
            "AvailabilityCondition",
            "ValidBetween",
            "DatedServiceJourney",
        ];
        for element in Read::new().only(kinds).open(path)? {
            parts.add(element?)?;
        }
        parts.calendar()
    }

    /// Whether a journey runs on a day.
    ///
    /// # Errors
    ///
    /// [`Error::NoDays`] if the delivery does not say it, or in a way that is not supported.
    pub fn runs(&self, journey: &ServiceJourney, day: Date) -> Result<bool, Error> {
        self.days(journey).map(|days| days.contains(day))
    }

    /// The days on which a journey runs, in their order.
    ///
    /// # Errors
    ///
    /// As for [`Calendar::runs`], and if there is no first or no last day.
    pub fn dates(&self, journey: &ServiceJourney) -> Result<Vec<Date>, Error> {
        self.days(journey)?.dates().ok_or_else(|| no_days(journey, "its days have no beginning or no end"))
    }

    fn days(&self, journey: &ServiceJourney) -> Result<Days, Error> {
        self.of(journey).map_err(|reason| no_days(journey, &reason))
    }

    fn of(&self, journey: &ServiceJourney) -> Result<Days, String> {
        let document = journey.document();
        let mut days: Option<Days> = None;
        for day_type in ["dayTypes/DayTypeRef", "dayTypes/DayType"].iter().flat_map(|path| journey.all(path))
        {
            let of_type = self.day_types.get(document, &day_type)?.clone()?;
            days.get_or_insert_default().add(&of_type);
        }
        let (mut available, mut removed, mut any) = (Days::default(), Days::default(), false);
        let single = journey.child("ValidBetween");
        let conditions = journey.child("validityConditions").map(|list| list.children().collect::<Vec<_>>());
        for condition in conditions.unwrap_or_default().into_iter().chain(single) {
            let condition = match condition.tag() {
                "AvailabilityCondition" | "ValidBetween" => Condition::new(&condition, document, self)?,
                "AvailabilityConditionRef" | "ValidityConditionRef" | "ValidBetweenRef" => {
                    self.conditions.get(document, &condition)?.clone()?
                }
                other => return Err(format!("{} is not supported", shorten(other))),
            };
            any = true;
            (if condition.available { &mut available } else { &mut removed }).add(&condition.days);
        }
        if any {
            // Conditions that only say when it does not run leave no day.
            let mut within = available;
            within.remove(&removed);
            if let Some(days) = &days {
                within.keep(days);
            }
            days = Some(within);
        }
        if let Some(id) = journey.id()
            && let Some(dated) = self.dated.find(document, id, None)
        {
            for dated in dated {
                days.get_or_insert_default().add(dated.as_ref().map_err(Clone::clone)?);
            }
        }
        days.ok_or_else(|| "it has neither day types nor availability conditions".into())
    }
}

fn no_days(element: &Element, reason: &str) -> Error {
    Error::NoDays { element: element.label(), reason: reason.to_owned() }
}

/// Objects by identifier. Some systems number the objects of each document anew, so that an identifier means the object of
/// the same document, if there is one.
#[derive(Clone)]
struct Index<T>(HashMap<Box<str>, Vec<Entry<T>>>);

#[derive(Clone)]
struct Entry<T> {
    document: Arc<str>,
    version: Option<Box<str>>,
    value: T,
}

impl<T> Default for Index<T> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<T> Index<T> {
    /// Without an identifier nothing can refer to it.
    fn add(&mut self, element: &Element, value: T) {
        if let Some(id) = element.id() {
            let version = element.version().map(Into::into);
            let entry = Entry { document: element.document_name(), version, value };
            // Mostly there is one, for which a list that grows would keep four places.
            self.0.entry(id.into()).or_insert_with(|| Vec::with_capacity(1)).push(entry);
        }
    }

    fn map<U>(self, mut change: impl FnMut(T) -> U) -> Index<U> {
        let mut entry =
            |Entry { document, version, value }| Entry { document, version, value: change(value) };
        Index(
            self.0
                .into_iter()
                .map(|(id, entries)| (id, entries.into_iter().map(&mut entry).collect()))
                .collect(),
        )
    }

    /// The objects that a reference may mean; `None` if there is none.
    fn find(&self, document: &str, id: &str, version: Option<&str>) -> Option<Vec<&T>> {
        let mut entries: Vec<_> = self.0.get(id)?.iter().collect();
        let mut narrow = |fits: &dyn Fn(&&Entry<T>) -> bool| {
            if entries.iter().any(fits) {
                entries.retain(fits);
            }
        };
        narrow(&|entry| *entry.document == *document);
        narrow(&|entry| version.is_none() || entry.version.as_deref() == version);
        Some(entries.into_iter().map(|entry| &entry.value).collect())
    }

    /// Every object that a reference may mean, or that an element is.
    fn all(&self, document: &str, element: &Element) -> Option<Vec<&T>> {
        let id = element.attribute("ref").or(element.id())?;
        self.find(document, id, element.version().or(element.attribute("versionRef")))
    }
}

impl<T: PartialEq> Index<T> {
    /// The object that a reference means, or that an element is.
    fn get(&self, document: &str, element: &Element) -> Result<&T, String> {
        let kind = element.tag().strip_suffix("Ref").unwrap_or(element.tag());
        let id = element.attribute("ref").or(element.id()).unwrap_or_default();
        let found = self.all(document, element);
        let found = found.ok_or_else(|| format!("{kind} {} is not in the delivery", shorten(id)))?;
        match found.split_first() {
            Some((first, more)) if more.iter().all(|other| other == first) => Ok(first),
            _ => Err(format!("{kind} {} is defined several times with different days", shorten(id))),
        }
    }
}

/// When something is valid, or when it is not.
#[derive(Clone, PartialEq)]
struct Condition {
    available: bool,
    days: Days,
}

/// What a condition may name.
trait Named {
    fn day_type(&self, document: &str, element: &Element) -> Result<Days, String>;
    fn condition(&self, document: &str, element: &Element) -> Result<Condition, String>;
    fn operating_day(&self, document: &str, element: &Element) -> Result<Date, String>;
}

impl Named for Calendar {
    fn day_type(&self, document: &str, element: &Element) -> Result<Days, String> {
        self.day_types.get(document, element)?.clone()
    }

    fn condition(&self, document: &str, element: &Element) -> Result<Condition, String> {
        self.conditions.get(document, element)?.clone()
    }

    fn operating_day(&self, _: &str, element: &Element) -> Result<Date, String> {
        date(element)
    }
}

impl Condition {
    /// What it says without the objects that it names.
    fn alone(element: &Element) -> Result<Self, String> {
        let known = [
            "alternativeTexts",
            "BrandingRef",
            "ConditionedObjectRef",
            "Description",
            "Extensions",
            "FromDate",
            "IsAvailable",
            "Name",
            "ToDate",
            "ValidDayBits",
            "WithConditionRef",
            "dayTypes",
            "operatingDays",
            "keyList",
            "privateCodes",
        ];
        if let Some(other) = element.children().find(|child| !known.contains(&child.tag())) {
            return Err(format!("{} with {} is not supported", element.tag(), shorten(other.tag())));
        }
        let condition = element.to::<AvailabilityCondition>();
        let available = condition.map_or(Ok(true), |condition| condition.is_available()).map_err(reason)?;
        Ok(Self { available, days: period(element, None, None)? })
    }

    fn new(element: &Element, document: &str, named: &impl Named) -> Result<Self, String> {
        let Self { available, mut days } = Self::alone(element)?;
        let day_types: Vec<_> = element.child("dayTypes").iter().flat_map(Element::children).collect();
        if !day_types.is_empty() {
            let mut of_types = Days::default();
            for day_type in day_types {
                of_types.add(&named.day_type(document, &day_type)?);
            }
            days.keep(&of_types);
        }
        let operating_days: Vec<_> =
            element.child("operatingDays").iter().flat_map(Element::children).collect();
        if !operating_days.is_empty() {
            let mut listed = Days::default();
            for day in operating_days {
                listed.add(&named.operating_day(document, &day)?.into());
            }
            days.keep(&listed);
        }
        if let Some(other) = element.child("WithConditionRef") {
            let other = named.condition(document, &other)?;
            if other.available { days.keep(&other.days) } else { days.remove(&other.days) }
        }
        Ok(Self { available, days })
    }
}

fn reason(error: Error) -> String {
    error.to_string()
}

fn date(element: &Element) -> Result<Date, String> {
    let date = element.bound("CalendarDate").map_err(reason)?;
    date.ok_or_else(|| format!("{} has no CalendarDate", element.label()))
}

/// The days of a period with optional bounds and day bits.
fn period(element: &Element, from: Option<Date>, to: Option<Date>) -> Result<Days, String> {
    let from = from.map_or_else(|| element.bound("FromDate"), |date| Ok(Some(date))).map_err(reason)?;
    let to = to.map_or_else(|| element.bound("ToDate"), |date| Ok(Some(date))).map_err(reason)?;
    let mut days = Days::between(from, to);
    if let Some(bits) = element.value("ValidDayBits") {
        let bits = day_bits(bits)
            .ok_or_else(|| format!("{}: ValidDayBits is not a row of 0 and 1", element.label()))?;
        let from = from.ok_or_else(|| format!("{} has day bits but no first day", element.label()))?;
        // A day without a bit is a day of the period; a bit without a day means nothing.
        days.only(from, bits);
    }
    Ok(days)
}

/// A period as an assignment uses it.
struct Period {
    /// It names its days one by one, so that the days of the week do not restrict them.
    listed: bool,
    days: Result<Days, String>,
    /// Its bounds are operating days, to be looked up when all are known.
    open: Option<Element>,
}

/// A condition as far as it is known when it is read. Germany has more than a million.
enum Stated {
    Known(Result<Condition, String>),
    /// By its place in the list of those that name other objects.
    Open(usize),
}

/// A journey that another one runs as, on one day.
struct Dated {
    document: Arc<str>,
    journey: Box<str>,
    day: Element,
}

/// What a delivery says about days, before it is put together.
#[derive(Default)]
struct Parts {
    day_types: Vec<DayType>,
    assignments: Vec<DayTypeAssignment>,
    periods: Index<Period>,
    operating_days: Index<Result<Date, String>>,
    conditions: Index<Stated>,
    /// Conditions that name other objects.
    open: Vec<Element>,
    dated: Vec<Dated>,
    size: Size,
}

/// Bytes held, as far as they depend on the delivery.
#[derive(Default)]
struct Size(usize);

impl Size {
    fn add(&mut self, bytes: usize) -> Result<(), Error> {
        self.0 += bytes;
        if self.0 > limits::CALENDAR_BYTES {
            return Err(Error::Limit { what: "bytes of a calendar", limit: limits::CALENDAR_BYTES });
        }
        Ok(())
    }
}

impl Parts {
    fn add(&mut self, element: Element) -> Result<(), Error> {
        self.size.add(element.size())?;
        match element.tag() {
            "DayType" => self.day_types.extend(element.to()),
            "DayTypeAssignment" => self.assignments.extend(element.to()),
            "OperatingDay" => self.operating_days.add(&element, date(&element)),
            "OperatingPeriod" | "UicOperatingPeriod" => {
                let bounds = ["FromOperatingDayRef", "ToOperatingDayRef"];
                let open = bounds.iter().any(|name| element.child(name).is_some()).then(|| element.clone());
                let listed = element.child("ValidDayBits").is_some();
                let days = period(&element, None, None);
                self.size.add(days.as_ref().map_or(0, |days| days.weeks.len()))?;
                self.periods.add(&element, Period { listed, days, open });
            }
            "DatedServiceJourney" => {
                // Another journey runs instead, or none.
                let runs = !matches!(element.value("ServiceAlteration"), Some("cancellation" | "replaced"));
                if let (true, Some(journey), Some(day)) =
                    (runs, element.reference("ServiceJourneyRef"), element.child("OperatingDayRef"))
                {
                    let (document, journey) = (element.document_name(), journey.into());
                    self.dated.push(Dated { document, journey, day });
                }
            }
            _ if ["WithConditionRef", "dayTypes", "operatingDays"]
                .iter()
                .any(|name| element.child(name).is_some()) =>
            {
                self.conditions.add(&element, Stated::Open(self.open.len()));
                self.open.push(element);
            }
            _ => {
                let condition = Condition::alone(&element);
                self.size.add(condition.as_ref().map_or(0, |condition| condition.days.weeks.len()))?;
                self.conditions.add(&element, Stated::Known(condition));
            }
        }
        Ok(())
    }

    fn calendar(mut self) -> Result<Calendar, Error> {
        // Which day types an assignment is for, by their places in the list.
        let mut index: Index<usize> = Index::default();
        for (number, day_type) in self.day_types.iter().enumerate() {
            index.add(day_type, number);
        }
        let mut assigned: Vec<Vec<DayTypeAssignment>> = self.day_types.iter().map(|_| Vec::new()).collect();
        for assignment in std::mem::take(&mut self.assignments) {
            let reference = assignment.child("DayTypeRef");
            let numbers = reference.and_then(|reference| index.all(assignment.document(), &reference));
            for number in numbers.into_iter().flatten() {
                if let Some(assigned) = assigned.get_mut(*number) {
                    assigned.push(assignment.clone());
                }
            }
        }
        let mut calendar = Calendar::default();
        let mut size = std::mem::take(&mut self.size);
        for (day_type, assignments) in std::mem::take(&mut self.day_types).into_iter().zip(assigned) {
            let days = self.of_day_type(&day_type, assignments);
            size.add(days.as_ref().map_or(0, |days| days.weeks.len()))?;
            calendar.day_types.add(&day_type, days);
        }
        let mut opened = Vec::new();
        for condition in &self.open {
            let building = Building { parts: &self, calendar: &calendar, depth: 0 };
            let of_condition = Condition::new(condition, condition.document(), &building);
            size.add(of_condition.as_ref().map_or(0, |condition| condition.days.weeks.len()))?;
            opened.push(of_condition);
        }
        calendar.conditions = std::mem::take(&mut self.conditions).map(|stated| match stated {
            Stated::Known(condition) => condition,
            Stated::Open(place) => opened.get(place).cloned().unwrap_or_else(|| Err(String::new())),
        });
        let mut dated: HashMap<(Arc<str>, Box<str>), Result<Days, String>> = HashMap::new();
        for Dated { document, journey, day } in &self.dated {
            let day = self.operating_day(document, day);
            let days =
                dated.entry((document.clone(), journey.clone())).or_insert_with(|| Ok(Days::default()));
            match (day, &mut *days) {
                (Ok(day), Ok(days)) => days.add(&day.into()),
                (Err(reason), Ok(_)) => *days = Err(reason),
                (_, Err(_)) => {}
            }
        }
        for ((document, id), value) in dated {
            size.add(value.as_ref().map_or(0, |days| days.weeks.len()))?;
            calendar.dated.0.entry(id).or_default().push(Entry { document, version: None, value });
        }
        Ok(calendar)
    }

    fn operating_day(&self, document: &str, element: &Element) -> Result<Date, String> {
        if element.tag() == "OperatingDay" {
            date(element)
        } else {
            self.operating_days.get(document, element)?.clone()
        }
    }

    /// The days of a period, and whether it names them one by one.
    fn period(&self, document: &str, reference: &Element) -> Result<(Days, bool), String> {
        let found = self.periods.all(document, reference).unwrap_or_default();
        let id = reference.attribute("ref").unwrap_or_default();
        let (first, more) = found
            .split_first()
            .ok_or_else(|| format!("the period {} is not in the delivery", shorten(id)))?;
        if more.iter().any(|other| other.days != first.days) {
            return Err(format!("the period {} is defined several times with different days", shorten(id)));
        }
        let Some(open) = &first.open else { return Ok((first.days.clone()?, first.listed)) };
        let bound = |name: &str| {
            let day = open.child(name);
            day.map(|day| self.operating_day(open.document(), &day)).transpose()
        };
        Ok((period(open, bound("FromOperatingDayRef")?, bound("ToOperatingDayRef")?)?, first.listed))
    }

    fn of_day_type(
        &self,
        day_type: &DayType,
        mut assignments: Vec<DayTypeAssignment>,
    ) -> Result<Days, String> {
        let days_of_week = days_of_week(day_type);
        let validity = day_type.child("ValidBetween").or(day_type.child("validityConditions/ValidBetween"));
        let validity = validity.map_or(Ok(Days::every_day()), |validity| period(&validity, None, None))?;
        assignments.sort_by_key(|assignment| {
            let order = assignment.attribute("order").and_then(|order| order.trim().parse::<u64>().ok());
            (order.unwrap_or(u64::MAX), assignment.is_available().ok() == Some(false))
        });
        // Whether the assignments say which days there are, or only what differs from the days of the week.
        let mut complete = days_of_week.is_none();
        let mut steps = Vec::new();
        for assignment in &assignments {
            let available = assignment.is_available().map_err(reason)?;
            let document = assignment.document();
            let day = match assignment.child("OperatingDayRef") {
                Some(day) => Some(self.operating_day(document, &day)?),
                None => assignment.date().map_err(reason)?,
            };
            let days = if let Some(day) = day {
                // A date that the days of the week have anyway shows that all dates are listed.
                if let (true, Some(Ok(of_week))) = (available, &days_of_week) {
                    complete |= of_week.contains(day) && validity.contains(day);
                }
                Days::from(day)
            } else {
                let reference =
                    ["OperatingPeriodRef", "UicOperatingPeriodRef", "OperatingPeriod", "UicOperatingPeriod"]
                        .iter()
                        .find_map(|name| assignment.child(name));
                let reference = reference
                    .ok_or_else(|| format!("{} has neither a date nor a period", assignment.label()))?;
                let (mut days, listed) = self.period(document, &reference)?;
                if let (true, false, Some(of_week)) = (available, listed, &days_of_week) {
                    days.keep(of_week.as_ref().map_err(Clone::clone)?);
                }
                complete |= available;
                days
            };
            steps.push((available, days));
        }
        // Days described in a way that is unknown here are known if they are listed.
        complete |= matches!(days_of_week, Some(Err(_))) && steps.iter().any(|(available, _)| *available);
        let mut days = match days_of_week {
            Some(days) if !complete => {
                let mut days = days?;
                days.keep(&validity);
                days
            }
            _ if steps.is_empty() => return Err(format!("{} has no days assigned", day_type.label())),
            _ => Days::default(),
        };
        for (available, step) in steps {
            if available { days.add(&step) } else { days.remove(&step) }
        }
        Ok(days)
    }
}

/// The days of the week a day type is for; `None` if it does not say, an error if it depends on more than that.
fn days_of_week(day_type: &DayType) -> Option<Result<Days, String>> {
    let properties = day_type.all("properties/PropertyOfDay");
    if properties.is_empty() {
        return None;
    }
    let mut week = [false; 7];
    for property in properties {
        for part in property.children() {
            let everything = matches!(
                part.text(),
                "AnyDay" | "anyDay" | "Perennially" | "EveryWeek" | "AllTides" | "normalDay"
            );
            if !everything && !matches!(part.tag(), "DaysOfWeek" | "Name" | "Description") {
                return Some(Err(format!("{} depends on {}", day_type.label(), shorten(part.tag()))));
            }
        }
        for name in property.value("DaysOfWeek").unwrap_or("Everyday").split_whitespace() {
            let days = match name {
                "Monday" => 0..1,
                "Tuesday" => 1..2,
                "Wednesday" => 2..3,
                "Thursday" => 3..4,
                "Friday" => 4..5,
                "Saturday" => 5..6,
                "Sunday" => 6..7,
                "Weekdays" => 0..5,
                "Weekend" => 5..7,
                "Everyday" => 0..7,
                "none" => 0..0,
                other => {
                    return Some(Err(format!("{}: {:?} is not a day", day_type.label(), shorten(other))));
                }
            };
            week.iter_mut().skip(days.start).take(days.len()).for_each(|day| *day = true);
        }
    }
    Some(Ok(Days::weekly(week)))
}

/// Conditions while the calendar is put together: they may name each other.
struct Building<'a> {
    parts: &'a Parts,
    calendar: &'a Calendar,
    /// Conditions around the one looked at. They may form a circle.
    depth: usize,
}

impl Named for Building<'_> {
    fn day_type(&self, document: &str, element: &Element) -> Result<Days, String> {
        self.calendar.day_type(document, element)
    }

    fn condition(&self, document: &str, element: &Element) -> Result<Condition, String> {
        let found = self.parts.conditions.all(document, element).unwrap_or_default();
        let other = match found[..] {
            [Stated::Known(condition)] => return condition.clone(),
            [Stated::Open(place)] => self.parts.open.get(*place),
            _ => None,
        };
        let other = other.ok_or_else(|| format!("the condition of {} is not there once", element.label()))?;
        if self.depth == 8 {
            return Err(format!("{} depends on too many others", other.label()));
        }
        Condition::new(other, other.document(), &Building { depth: self.depth + 1, ..*self })
    }

    fn operating_day(&self, document: &str, element: &Element) -> Result<Date, String> {
        self.parts.operating_day(document, element)
    }
}

/// A set of days. It may have no beginning or no end, but outside of a range of days it repeats every week.
#[derive(Clone, Default, PartialEq)]
struct Days {
    /// The first day of the range, a Monday.
    start: i64,
    /// One byte for each week of the range, one bit for each day.
    weeks: Vec<u8>,
    /// Every week before the range, and every week after it.
    before: u8,
    after: u8,
}

const EVERY_DAY: u8 = 0b111_1111;

/// The Monday of a week, and the bit of the day.
fn split(day: Date) -> (i64, u8) {
    let of_week = day.weekday() - 1;
    (day.days - i64::from(of_week), 1 << of_week)
}

/// Outside of these years, a day is no day but a way to say that there is no beginning or no end. This also keeps sets
/// small: some deliveries are valid until the year 9999.
const YEARS: std::ops::Range<i32> = 1900..2200;

impl From<Date> for Days {
    fn from(day: Date) -> Self {
        if !YEARS.contains(&day.year()) {
            return Self::default();
        }
        let (start, bit) = split(day);
        Self { start, weeks: vec![bit], before: 0, after: 0 }
    }
}

impl Days {
    fn every_day() -> Self {
        Self::weekly([true; 7])
    }

    fn weekly(week: [bool; 7]) -> Self {
        let week = week.iter().rev().fold(0, |bits, day| bits << 1 | u8::from(*day));
        // 1970-01-05 was a Monday.
        Self { start: 4, weeks: Vec::new(), before: week, after: week }
    }

    /// Every day between two days, both included.
    fn between(from: Option<Date>, to: Option<Date>) -> Self {
        if from > to && to.is_some() {
            return Self::default();
        }
        let from = from.filter(|from| from.year() >= YEARS.start);
        let to = to.filter(|to| to.year() < YEARS.end);
        let mut days = Self::every_day();
        if let Some(from) = from {
            let (start, bit) = split(from);
            days = Self { start, weeks: vec![EVERY_DAY & !(bit - 1)], before: 0, after: EVERY_DAY };
        }
        if let Some(to) = to {
            let (monday, bit) = split(to);
            if from.is_none() {
                days.start = monday;
            }
            days.cover(to);
            let last = days.weeks.len() - usize::from(monday >= days.start);
            if let Some(week) = days.weeks.get_mut(last) {
                *week &= bit | (bit - 1);
            }
            days.after = 0;
        }
        days
    }

    /// Makes the range last until a day. The days stay the same.
    fn cover(&mut self, day: Date) {
        let weeks = usize::try_from((split(day).0 - self.start) / 7 + 1).unwrap_or_default();
        if weeks > self.weeks.len() && day.year() < YEARS.end {
            self.weeks.resize(weeks, self.after);
        }
    }

    /// Takes out each day from the first on whose bit is not set.
    fn only(&mut self, first: Date, bits: impl Iterator<Item = bool>) {
        let mut day = first;
        for runs in bits {
            if day.year() >= YEARS.end || self.after == 0 && split(day).0 >= self.end() {
                return;
            }
            self.cover(day);
            let (monday, bit) = split(day);
            let week = usize::try_from((monday - self.start) / 7).ok();
            if !runs && let Some(week) = week.and_then(|week| self.weeks.get_mut(week)) {
                *week &= !bit;
            }
            day = day.next();
        }
    }

    fn week(&self, monday: i64) -> u8 {
        if monday < self.start {
            return self.before;
        }
        let week = usize::try_from((monday - self.start) / 7).ok();
        week.and_then(|week| self.weeks.get(week)).copied().unwrap_or(self.after)
    }

    fn contains(&self, day: Date) -> bool {
        let (monday, bit) = split(day);
        self.week(monday) & bit != 0
    }

    fn end(&self) -> i64 {
        self.start + self.weeks.len() as i64 * 7
    }

    fn combine(&mut self, other: &Self, with: impl Fn(u8, u8) -> u8) {
        // A set without a range has no place in time.
        let ranges = [&*self, other].into_iter().filter(|days| !days.weeks.is_empty());
        let start = ranges.clone().map(|days| days.start).min().unwrap_or(4);
        let end = ranges.map(Self::end).max().unwrap_or(4);
        let weeks = (0..(end - start) / 7).map(|week| start + week * 7);
        *self = Self {
            start,
            weeks: weeks.map(|monday| with(self.week(monday), other.week(monday))).collect(),
            before: with(self.before, other.before),
            after: with(self.after, other.after),
        };
    }

    fn add(&mut self, other: &Self) {
        self.combine(other, |a, b| a | b);
    }

    fn keep(&mut self, other: &Self) {
        self.combine(other, |a, b| a & b);
    }

    fn remove(&mut self, other: &Self) {
        self.combine(other, |a, b| a & !b);
    }

    /// `None` if they have no beginning or no end.
    fn dates(&self) -> Option<Vec<Date>> {
        if self.before | self.after != 0 {
            return None;
        }
        let mondays = (self.start..).step_by(7);
        let days = mondays.zip(&self.weeks).flat_map(|(monday, week)| {
            (0..7).filter(move |day| week & 1 << day != 0).map(move |day| Date { days: monday + day })
        });
        Some(days.collect())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn date(text: &str) -> Date {
        text.parse().unwrap()
    }

    #[test]
    fn sets_of_days_may_have_no_end() {
        let from = Days::between(Some(date("2027-01-06")), None);
        for (day, there) in [("2027-01-05", false), ("2027-01-06", true), ("2199-01-01", true)] {
            assert_eq!(from.contains(date(day)), there, "{day}");
        }
        assert!(from.dates().is_none());
        let mut mondays = Days::weekly([true, false, false, false, false, false, false]);
        assert!(mondays.contains(date("1900-01-01")) && mondays.contains(date("2027-01-11")));
        mondays.keep(&Days::between(Some(date("2027-01-04")), Some(date("2027-01-31"))));
        let dates =
            |days: &Days| days.dates().unwrap().iter().map(ToString::to_string).collect::<Vec<_>>().join(" ");
        assert_eq!(dates(&mondays), "2027-01-04 2027-01-11 2027-01-18 2027-01-25");
        mondays.remove(&date("2027-01-11").into());
        mondays.add(&date("2030-01-01").into());
        assert_eq!(dates(&mondays), "2027-01-04 2027-01-18 2027-01-25 2030-01-01");
        let mut rest = Days::every_day();
        rest.remove(&mondays);
        assert!(!rest.contains(date("2027-01-04")) && rest.contains(date("2027-01-05")));
    }

    #[test]
    fn a_period_has_every_day_from_the_first_to_the_last() {
        let days = |from: &str, to: &str| Days::between(Some(date(from)), Some(date(to))).dates();
        for (from, to, count) in [
            ("2027-01-06", "2027-01-06", 1),
            ("2027-01-04", "2027-01-10", 7),
            ("2027-01-06", "2027-01-12", 7),
            ("2026-12-14", "2027-12-12", 364),
            ("2027-01-07", "2027-01-05", 0),
            ("2027-02-01", "2027-01-05", 0),
        ] {
            let days = days(from, to).unwrap();
            assert_eq!(days.len(), count, "{from} {to}");
            assert!(days.iter().all(|day| (date(from)..=date(to)).contains(day)));
        }
        assert_eq!(days("2027-01-06", "9999-12-31"), None, "the end of time is no day");
        let until = Days::between(None, Some(date("2027-01-06")));
        assert!(until.contains(date("1999-01-01")) && until.contains(date("2027-01-06")));
        assert!(!until.contains(date("2027-01-07")));
    }

    #[test]
    fn a_calendar_is_limited() {
        let file = std::env::temp_dir().join(format!("netex-calendar-{}.xml", std::process::id()));
        let read = |count: usize| {
            let period = "<FromDate>1900-01-01</FromDate><ToDate>2199-12-31</ToDate></OperatingPeriod>";
            let periods: String =
                (0..count).map(|id| format!("<OperatingPeriod id='{id}'>{period}")).collect();
            let start =
                "<PublicationDelivery xmlns='http://www.netex.org.uk/netex'><ServiceCalendarFrame><all>";
            std::fs::write(
                &file,
                format!("{start}{periods}</all></ServiceCalendarFrame></PublicationDelivery>"),
            )
            .unwrap();
            Calendar::read(&file)
        };
        assert!(read(60).is_ok());
        assert!(matches!(read(70), Err(Error::Limit { .. })), "16 kB of days from 150 bytes");
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn bits_take_days_out() {
        let bits = |to: Option<&str>, bits: &str| {
            let mut days = Days::between(Some(date("2027-01-06")), to.map(date));
            days.only(date("2027-01-06"), day_bits(bits).unwrap());
            days
        };
        let three = bits(Some("2027-01-09"), "101");
        assert_eq!(three.dates().unwrap(), [6, 8, 9].map(|day| date(&format!("2027-01-0{day}"))));
        assert_eq!(bits(Some("2027-01-07"), &"1".repeat(50)).dates().unwrap().len(), 2);
        let open = bits(None, &"0".repeat(20));
        assert!(!open.contains(date("2027-01-25")) && open.contains(date("2027-01-26")));
    }
}
