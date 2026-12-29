//! Typed objects for the parts of NeTEx that make up a timetable.

use std::{fmt, ops::Deref};

use crate::{
    Error,
    element::Element,
    time::{Date, Time, day_bits, degrees},
};

/// What can be read from a delivery: [`Element`] for everything, or a typed object such as [`Line`].
pub trait Kind: Sized + sealed::Sealed {
    /// The names of its elements; empty for all.
    #[doc(hidden)]
    const NAMES: &'static [&'static str];

    /// The element as this kind, if it is one.
    fn from_element(element: &Element) -> Option<Self>;
}

mod sealed {
    pub trait Sealed {}
}

impl sealed::Sealed for Element {}

impl Kind for Element {
    const NAMES: &'static [&'static str] = &[];

    fn from_element(element: &Element) -> Option<Self> {
        Some(element.clone())
    }
}

macro_rules! kinds {
    ($($(#[$doc:meta])* $kind:ident [$($name:literal),+] {
        $($(#[$value_doc:meta])* $value:ident: $how:ident($($path:literal),+);)*
    })*) => {$(
        $(#[$doc])*
        ///
        /// It dereferences to [`Element`], which gives access to everything else in the object.
        #[derive(Clone)]
        pub struct $kind(Element);

        impl sealed::Sealed for $kind {}

        impl Kind for $kind {
            const NAMES: &'static [&'static str] = &[$($name),+];

            fn from_element(element: &Element) -> Option<Self> {
                Self::NAMES.contains(&element.tag()).then(|| Self(element.clone()))
            }
        }

        impl Deref for $kind {
            type Target = Element;

            fn deref(&self) -> &Element {
                &self.0
            }
        }

        impl fmt::Debug for $kind {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }

        impl $kind {
            $($(#[$value_doc])* pub fn $value(&self) -> kinds!(@type $how) {
                kinds!(@$how self $($path),+)
            })*
        }
    )*};
    (@type text) => { Option<&str> };
    (@type reference) => { Option<&str> };
    (@type references) => { Vec<&str> };
    (@type location) => { Result<Option<Location>, Error> };
    (@type bound) => { Result<Option<Date>, Error> };
    (@type dates) => { Result<Vec<Date>, Error> };
    (@type truth) => { Result<bool, Error> };
    // The first path that leads to something.
    (@text $self:ident $($path:literal),+) => { None$(.or_else(|| $self.value($path).filter(|text| !text.is_empty())))+ };
    (@reference $self:ident $($path:literal),+) => { None$(.or_else(|| $self.reference($path)))+ };
    (@references $self:ident $($path:literal),+) => { [$($self.references($path)),+].concat() };
    (@location $self:ident $path:literal) => { $self.0.location($path) };
    (@bound $self:ident $path:literal) => { $self.0.bound($path) };
    (@dates $self:ident $path:literal) => { $self.0.dates($path) };
    (@truth $self:ident $path:literal) => { $self.0.truth($path) };
}

kinds! {
    /// A company that operates vehicles.
    Operator ["Operator"] {
        /// The name.
        name: text("Name", "Name/Text");
        /// The short name.
        short_name: text("ShortName", "ShortName/Text");
        /// The code passengers know.
        public_code: text("PublicCode");
    }

    /// A line, as passengers know it.
    Line ["Line"] {
        /// The name.
        name: text("Name", "Name/Text");
        /// The short name.
        short_name: text("ShortName", "ShortName/Text");
        /// The number or letter passengers know.
        public_code: text("PublicCode");
        /// The internal number.
        private_code: text("PrivateCode");
        /// The mode, such as `bus`, `rail` or `tram`.
        transport_mode: text("TransportMode");
        /// Identifiers of the operators, the main one first.
        operators: references("OperatorRef", "additionalOperators/OperatorRef");
        /// Identifier of the authority.
        authority: reference("AuthorityRef");
    }

    /// A stop as used in timetables. A [`PassengerStopAssignment`] links it to a stop place or quay.
    ScheduledStopPoint ["ScheduledStopPoint"] {
        /// The name.
        name: text("Name", "Name/Text");
        /// The code passengers know.
        public_code: text("PublicCode");
        /// The position.
        location: location("Location");
    }

    /// A place with one or more quays: a station, a pair of bus stops.
    StopPlace ["StopPlace"] {
        /// The name.
        name: text("Name", "Name/Text");
        /// The code passengers know.
        public_code: text("PublicCode");
        /// Identifier of the stop place this one belongs to.
        parent: reference("ParentSiteRef");
        /// The position.
        location: location("Centroid/Location");
    }

    /// A platform, a bus stop, a berth: where passengers board.
    Quay ["Quay"] {
        /// The name.
        name: text("Name", "Name/Text");
        /// The code passengers know.
        public_code: text("PublicCode");
        /// The position.
        location: location("Centroid/Location");
    }

    /// Links a [`ScheduledStopPoint`] to a stop place or quay.
    PassengerStopAssignment ["PassengerStopAssignment"] {
        /// Identifier of the scheduled stop point.
        stop_point: reference("ScheduledStopPointRef");
        /// Identifier of the stop place.
        stop_place: reference("StopPlaceRef");
        /// Identifier of the quay.
        quay: reference("QuayRef");
    }

    /// The destination shown on the vehicle.
    DestinationDisplay ["DestinationDisplay"] {
        /// The name.
        name: text("Name", "Name/Text");
        /// The text on the front of the vehicle.
        front_text: text("FrontText", "FrontText/Text");
    }

    /// The sequence of stops that journeys follow.
    ServiceJourneyPattern ["ServiceJourneyPattern"] {
        /// The name.
        name: text("Name", "Name/Text");
        /// Identifier of the line.
        line: reference("RouteView/LineRef");
        /// Identifier of the destination display at its start.
        destination_display: reference("DestinationDisplayRef");
    }

    /// One stop of a [`ServiceJourneyPattern`]. Passing times refer to it rather than to the stop itself.
    StopPointInJourneyPattern ["StopPointInJourneyPattern"] {
        /// Identifier of the scheduled stop point.
        stop_point: reference("ScheduledStopPointRef");
        /// Identifier of the destination display from here on, if it changes.
        destination_display: reference("DestinationDisplayRef");
    }

    /// A passenger journey that runs on each of its operating days.
    ServiceJourney ["ServiceJourney"] {
        /// The name.
        name: text("Name", "Name/Text");
        /// The internal number.
        private_code: text("PrivateCode");
        /// The mode, such as `bus`, `rail` or `tram`.
        transport_mode: text("TransportMode");
        /// Identifier of the line. Many deliveries state it only on the pattern.
        line: reference("LineRef");
        /// Identifier of the pattern.
        pattern: reference("ServiceJourneyPatternRef", "JourneyPatternRef");
        /// Identifier of the operator.
        operator: reference("OperatorRef");
        /// Identifiers of the day types on which it runs.
        day_types: references("dayTypes/DayTypeRef");
        /// Identifiers of its availability conditions, which some deliveries use instead of day types.
        conditions: references("validityConditions/AvailabilityConditionRef");
    }

    /// A type of day, such as school days. [`DayTypeAssignment`]s define which dates it covers.
    DayType ["DayType"] {
        /// The name.
        name: text("Name", "Name/Text");
        /// Days of the week, such as `Monday Tuesday`, as written.
        days_of_week: text("properties/PropertyOfDay/DaysOfWeek");
    }

    /// Assigns a [`DayType`] to a date or to the days of a period.
    DayTypeAssignment ["DayTypeAssignment"] {
        /// Identifier of the day type.
        day_type: reference("DayTypeRef");
        /// Identifier of the operating period.
        operating_period: reference("OperatingPeriodRef", "UicOperatingPeriodRef");
        /// The date.
        date: bound("Date");
        /// Whether the days are added to the day type or removed from it. `true` unless stated.
        is_available: truth("isAvailable");
    }

    /// All or some of the days between two dates. Includes `UicOperatingPeriod`.
    OperatingPeriod ["OperatingPeriod", "UicOperatingPeriod"] {
        /// The first day.
        from_date: bound("FromDate");
        /// The last day, included.
        to_date: bound("ToDate");
        /// The active days: every day whose bit is 1. As in the standard, days without a bit are active too, and so is
        /// every day if there are no bits. It is an error if a bound is missing.
        dates: dates("ValidDayBits");
    }

    /// The days on which something is valid or not.
    AvailabilityCondition ["AvailabilityCondition"] {
        /// The first day.
        from_date: bound("FromDate");
        /// The last day, included.
        to_date: bound("ToDate");
        /// The active days, as for an [`OperatingPeriod`].
        dates: dates("ValidDayBits");
        /// Whether the days are those on which something is valid, or those on which it is not. `true` unless stated.
        is_available: truth("IsAvailable");
    }
}

/// A position in WGS 84.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Location {
    /// Degrees east.
    pub longitude: f64,
    /// Degrees north.
    pub latitude: f64,
}

/// One stop of a journey.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct StopTime {
    /// The `TimetabledPassingTime` or `Call` with its complete content.
    pub element: Element,
    /// When the vehicle arrives.
    pub arrival: Option<Time>,
    /// When it departs.
    pub departure: Option<Time>,
}

impl StopTime {
    /// Identifier of the [`StopPointInJourneyPattern`], used by passing times.
    pub fn point(&self) -> Option<&str> {
        self.element.reference("StopPointInJourneyPatternRef")
    }

    /// Identifier of the [`ScheduledStopPoint`], used by calls.
    pub fn stop_point(&self) -> Option<&str> {
        self.element.reference("ScheduledStopPointRef")
    }
}

impl ServiceJourney {
    /// The stops with their times, from passing times or calls. Day offsets are included.
    ///
    /// ```no_run
    /// # for journey in netex::read::<netex::ServiceJourney>("delivery.zip")? { let journey = journey?;
    /// for stop in journey.times()? {
    ///     if let Some(departure) = stop.departure {
    ///         println!("{departure}"); // 25:10:00
    ///     }
    /// }
    /// # }
    /// # Ok::<(), netex::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`] if a time or a day offset is malformed.
    pub fn times(&self) -> Result<Vec<StopTime>, Error> {
        let passing = self.all("passingTimes/TimetabledPassingTime").into_iter().map(|element| {
            let arrival = self.time(&element, "ArrivalTime", "ArrivalDayOffset")?;
            let departure = self.time(&element, "DepartureTime", "DepartureDayOffset")?;
            Ok(StopTime { element, arrival, departure })
        });
        let calls = self.all("calls/Call").into_iter().map(|element| {
            let arrival = self.time(&element, "Arrival/Time", "Arrival/DayOffset")?;
            let departure = self.time(&element, "Departure/Time", "Departure/DayOffset")?;
            Ok(StopTime { element, arrival, departure })
        });
        passing.chain(calls).collect()
    }

    fn time(&self, stop: &Element, time: &str, offset: &str) -> Result<Option<Time>, Error> {
        let Some(text) = stop.value(time) else { return Ok(None) };
        let offset = stop.value(offset);
        match Time::new(text, offset) {
            Some(time) => Ok(Some(time)),
            None if Time::new(text, None).is_none() => Err(self.invalid(text, "a time")),
            None => Err(self.invalid(offset.unwrap_or_default(), "a number of days")),
        }
    }
}

impl ServiceJourneyPattern {
    /// Its stops, in their order.
    pub fn stops(&self) -> Vec<StopPointInJourneyPattern> {
        let stops = self.all("pointsInSequence/StopPointInJourneyPattern");
        stops.into_iter().map(StopPointInJourneyPattern).collect()
    }
}

impl StopPlace {
    /// Its quays.
    pub fn quays(&self) -> Vec<Quay> {
        self.all("quays/Quay").into_iter().map(Quay).collect()
    }
}

/// Values more than one kind has.
impl Element {
    fn invalid(&self, value: &str, expected: &'static str) -> Error {
        Error::invalid(&self.label(), value, expected)
    }

    fn location(&self, path: &str) -> Result<Option<Location>, Error> {
        let value = |name: &str, limit: f64| {
            let path = format!("{path}/{name}");
            let Some(text) = self.value(&path) else { return Ok(None) };
            let degrees = degrees(text).filter(|degrees| degrees.abs() <= limit);
            degrees.map(Some).ok_or_else(|| self.invalid(text, "a position in degrees"))
        };
        match (value("Longitude", 180.0)?, value("Latitude", 90.0)?) {
            (Some(longitude), Some(latitude)) => Ok(Some(Location { longitude, latitude })),
            (None, None) => Ok(None),
            _ => Err(self.invalid("", "a position with longitude and latitude")),
        }
    }

    pub(crate) fn bound(&self, path: &str) -> Result<Option<Date>, Error> {
        let Some(text) = self.value(path) else { return Ok(None) };
        Date::bound(text).map(Some).ok_or_else(|| self.invalid(text, "a date"))
    }

    fn dates(&self, bits: &str) -> Result<Vec<Date>, Error> {
        let (Some(from), Some(to)) = (self.bound("FromDate")?, self.bound("ToDate")?) else {
            return Err(self.invalid("", "a period with a first and a last day"));
        };
        let text = self.value(bits).unwrap_or_default();
        let bits = day_bits(text).ok_or_else(|| self.invalid(text, "a row of 0 and 1"))?;
        from.listed(to, bits)
            .ok_or_else(|| self.invalid(&format!("{from} to {to}"), "a period of at most 40,000 days"))
    }

    fn truth(&self, path: &str) -> Result<bool, Error> {
        match self.value(path) {
            None | Some("true" | "1") => Ok(true),
            Some("false" | "0") => Ok(false),
            Some(text) => Err(self.invalid(text, "true or false")),
        }
    }
}
