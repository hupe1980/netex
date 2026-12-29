//! One document, read once: its findings, and what it leaves open.

use std::{
    io::Read,
    sync::{Arc, atomic::AtomicBool},
};

use quick_xml::events::BytesStart;

use crate::{
    Rule, limits,
    refs::{Hash, How, Known, Map, Names, Objects, Target},
    speed::{Area, PLACE, Pairs, Speeds, Stops, Trips},
    text::number,
    time::{Stamp, day_bits, day_offset, degrees, show_time, time_of_day},
    xml::{Event, Fault, Xml, attributes, shorten},
};

/// A finding that stands on its own.
pub(crate) struct Hit {
    pub(crate) rule: Rule,
    /// Where its element, or for an unreadable document the fault, begins.
    pub(crate) at: u64,
    pub(crate) message: String,
}

/// References to one object that the document does not hold.
#[derive(Clone)]
pub(crate) struct Open {
    pub(crate) count: u64,
    pub(crate) at: u64,
    /// The name of the first reference.
    pub(crate) element: Arc<str>,
    /// The document has the object in another version.
    pub(crate) version_differs: bool,
    /// The object is of a kind that is not remembered beyond its document.
    pub(crate) local: bool,
}

/// What one document adds to the report.
pub(crate) struct Facts {
    pub(crate) bytes: u64,
    pub(crate) objects: u64,
    /// Objects that other documents may name.
    pub(crate) remembered: usize,
    pub(crate) references: u64,
    /// Findings for each rule, of which `hits` holds the first.
    pub(crate) counts: [u64; Rule::ALL.len()],
    pub(crate) hits: Vec<Hit>,
    pub(crate) open: Map<Target, Open>,
    /// Stops between which journeys are too fast.
    pub(crate) fast: Pairs,
    /// Trips between stops whose positions are not in the document, or the stops if it has no trips.
    pub(crate) trips: Trips,
    pub(crate) stops: Stops,
    pub(crate) complete: bool,
}

/// A reference to an object that was not defined before it.
struct Pending {
    target: Target,
    at: u64,
    element: u32,
    local: bool,
}

/// Reads documents one after the other.
pub(crate) struct Scanner {
    hash: Hash,
    /// Findings kept for each rule and document.
    examples: usize,
    objects: Objects,
    pending: Vec<Pending>,
    names: Names,
}

impl Scanner {
    pub(crate) fn new(hash: Hash, examples: usize) -> Self {
        Self { hash, examples, objects: Objects::default(), pending: Vec::new(), names: Names::default() }
    }

    /// `None` when stopped.
    pub(crate) fn scan(&mut self, input: impl Read, stop: &AtomicBool, known: &mut Known) -> Option<Facts> {
        self.objects.clear();
        self.pending.clear();
        let mut document = Document {
            facts: Facts {
                bytes: 0,
                objects: 0,
                remembered: 0,
                references: 0,
                counts: [0; Rule::ALL.len()],
                hits: Vec::new(),
                open: Map::default(),
                fast: Pairs::default(),
                trips: Trips::default(),
                stops: Stops::default(),
                complete: true,
            },
            examples: self.examples,
            starts: Vec::new(),
            field: None,
            text: String::new(),
            periods: Vec::new(),
            journey: None,
            stop: None,
            departs: false,
            location: None,
            places: Vec::new(),
            link: None,
            speeds: Speeds::default(),
            extension: None,
        };
        let mut xml = Xml::new(input, stop);
        let result = loop {
            let at = xml.position();
            match xml.next() {
                Ok(Event::Start(tag, empty)) => {
                    if let Err(fault) = self.start(&mut document, known, &tag, empty, at) {
                        break Err(fault);
                    }
                }
                Ok(Event::End) => document.end(),
                Ok(Event::Text(text) | Event::Reference(text)) => document.text(&text),
                Ok(Event::Other) => {}
                Ok(Event::Eof) => break Ok(()),
                Err(fault) => break Err(fault),
            }
        };
        document.facts.bytes = xml.position();
        match result {
            Ok(()) => {}
            Err(Fault::Stopped) => return None,
            Err(Fault::Unreadable(reason)) => {
                document.facts.complete = false;
                document.hit(Rule::Unreadable, xml.start(), reason);
            }
        }
        let mut facts = document.facts;
        (facts.trips, facts.stops) = document.speeds.settle(&mut facts.fast);
        Some(self.settle(facts))
    }

    fn start(
        &mut self,
        document: &mut Document,
        known: &mut Known,
        tag: &BytesStart<'_>,
        empty: bool,
        at: u64,
    ) -> Result<(), Fault> {
        let name = tag.local_name();
        let name = name.as_ref();
        let (mut id, mut version, mut reference, mut external, mut order) = (None, None, None, false, None);
        // What tells objects of one identifier and version apart, besides their kind.
        let mut variant = 0;
        let hash = &mut self.hash;
        attributes(tag, |key, value| match key {
            // Without a name nothing can refer to it.
            "id" if !value.is_empty() => id = Some(hash.text(value)),
            "ref" => reference = Some(hash.text(value)),
            "version" => version = Some(hash.version(value)),
            "versionRef" => external = true,
            "order" => {
                order = value.trim().parse().ok();
                variant ^= hash.text(value);
            }
            "attributeName" | "useForLanguage" => variant ^= hash.text(value).rotate_left(1),
            _ => {}
        })?;
        // An extension may hold anything. Its objects can be named, but what the standard asks of them is open.
        let extension = document.extension.is_some();
        if let Some(id) = id {
            document.facts.objects += 1;
            let version = version.unwrap_or_default();
            let new = self.objects.add(id, version, (self.hash.text(name) ^ variant) as u32);
            if !new && !extension {
                document.hit(Rule::IdDuplicate, at, String::new());
            }
            if !is_local(name) {
                known.add(id, version);
                document.facts.remembered += 1;
            }
        }
        // The types of frames are those of a profile, not objects of a delivery.
        if let Some(id) = reference
            && name != "TypeOfFrameRef"
            && !extension
        {
            document.facts.references += 1;
            let target = match version {
                Some(version) if !external => Target { id, version, how: How::Inside },
                _ => Target { id, version: 0, how: How::Outside },
            };
            if !self.objects.resolves(target) {
                let local = name.strip_suffix("Ref").is_some_and(is_local);
                let element = self.names.number(self.hash.text(name), name);
                self.pending.push(Pending { target, at, element, local });
            }
        }
        if document.facts.objects > limits::ENTRIES as u64
            || self.pending.len() > limits::ENTRIES
            || document.speeds.len() > limits::ENTRIES
        {
            return Err(Fault::Unreadable(format!(
                "it has more than {} objects, references to what comes later, or trips between stops",
                number(limits::ENTRIES as u64)
            )));
        }
        document.start(name, Attributes { id, reference, order }, at);
        if empty {
            document.end();
        }
        Ok(())
    }

    /// Looks up the references to what came after them, and gathers those that stay open.
    fn settle(&mut self, mut facts: Facts) -> Facts {
        for Pending { target, at, element, local } in self.pending.drain(..) {
            if !self.objects.resolves(target) {
                let open = facts.open.entry(target).or_insert_with(|| Open {
                    count: 0,
                    at,
                    element: self.names.name(element),
                    version_differs: self.objects.has_id(target.id),
                    local,
                });
                open.count += 1;
            }
        }
        facts
    }
}

/// Kinds that make up most of a delivery and that others do not name from outside of their document. Remembering
/// them for all documents would take gigabytes.
fn is_local(kind: &str) -> bool {
    matches!(kind, "TimetabledPassingTime" | "NoticeAssignment" | "Call")
}

/// Attributes of an element, the first two as hashes.
#[derive(Clone, Copy)]
struct Attributes {
    id: Option<u64>,
    reference: Option<u64>,
    order: Option<u64>,
}

/// Elements whose text matters.
#[derive(Clone, Copy)]
enum Field {
    From,
    To,
    Bits,
    Arrival,
    ArrivalDay,
    Departure,
    DepartureDay,
    Longitude,
    Latitude,
    Mode,
}

/// Bounds and day bits inside one element.
struct Period {
    /// The depth of that element.
    depth: usize,
    from: Option<Stamp>,
    to: Option<Stamp>,
    /// How many, and whether one is set.
    bits: Option<(i64, bool)>,
}

/// The times of a journey, up to the stop before.
struct Journey {
    depth: usize,
    last: Option<i64>,
    /// The last stop with a time.
    at: Option<Point>,
    order: Option<u64>,
    /// Nothing more to look for: gone back once, or not in the order of the way.
    done: bool,
}

/// How a stop of a journey is named.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Point {
    /// As a point in a journey pattern.
    InPattern(u64),
    /// As a stop of the timetable.
    Stop(u64),
}

/// One stop of a journey.
#[derive(Default)]
struct Stop {
    depth: usize,
    at: u64,
    point: Option<Point>,
    /// One of its times could not be read.
    broken: bool,
    order: Option<u64>,
    arrival: Option<i64>,
    arrival_day: i64,
    departure: Option<i64>,
    departure_day: i64,
}

#[derive(Default)]
struct Location {
    depth: usize,
    longitude: Option<f64>,
    latitude: Option<f64>,
    broken: bool,
}

/// An object with a position of its own: a stop of the timetable, a stop place or a quay.
struct Place {
    depth: usize,
    id: u64,
    at: u64,
}

/// An object that links a stop to something else.
struct Link {
    depth: usize,
    /// The point in a journey pattern, or `None` in a stop assignment.
    point: Option<u64>,
    stop: Option<u64>,
    stop_place: Option<u64>,
    quay: Option<u64>,
}

struct Document {
    facts: Facts,
    examples: usize,
    /// Where the open elements began.
    starts: Vec<u64>,
    field: Option<Field>,
    text: String,
    periods: Vec<Period>,
    journey: Option<Journey>,
    stop: Option<Stop>,
    /// In a call: inside `Departure`, not `Arrival`.
    departs: bool,
    location: Option<Location>,
    places: Vec<Place>,
    link: Option<Link>,
    speeds: Speeds,
    /// The depth of the open `Extensions`.
    extension: Option<usize>,
}

impl Document {
    fn hit(&mut self, rule: Rule, at: u64, message: String) {
        if let Some(count) = self.facts.counts.get_mut(rule.index()) {
            *count += 1;
            if *count <= self.examples as u64 {
                self.facts.hits.push(Hit { rule, at, message });
            }
        }
    }

    fn start(&mut self, name: &str, Attributes { id, reference, order }: Attributes, at: u64) {
        self.starts.push(at);
        let depth = self.starts.len();
        if self.extension.is_some() {
            return;
        }
        self.text.clear();
        self.field = match name {
            "FromDate" => Some(Field::From),
            "ToDate" => Some(Field::To),
            "ValidDayBits" => Some(Field::Bits),
            // Of the stop itself: inside of it, connecting journeys have times as well.
            "ArrivalTime" if self.in_stop(1) => Some(Field::Arrival),
            "ArrivalDayOffset" if self.in_stop(1) => Some(Field::ArrivalDay),
            "DepartureTime" if self.in_stop(1) => Some(Field::Departure),
            "DepartureDayOffset" if self.in_stop(1) => Some(Field::DepartureDay),
            "Longitude" => Some(Field::Longitude),
            "Latitude" => Some(Field::Latitude),
            "TransportMode" => Some(Field::Mode),
            "Time" if self.in_stop(2) => Some(if self.departs { Field::Departure } else { Field::Arrival }),
            "DayOffset" if self.in_stop(2) => {
                Some(if self.departs { Field::DepartureDay } else { Field::ArrivalDay })
            }
            _ => {
                match name {
                    "passingTimes" | "calls" => {
                        self.journey =
                            Some(Journey { depth, last: None, at: None, order: None, done: false });
                    }
                    "TimetabledPassingTime" | "Call" if self.journey.is_some() => {
                        self.stop = Some(Stop { depth, at, order, ..Stop::default() });
                    }
                    "Arrival" | "Departure" if self.in_stop(1) => self.departs = name == "Departure",
                    "StopPointInJourneyPatternRef" | "TimingPointInJourneyPatternRef" if self.in_stop(1) => {
                        if let Some(stop) = &mut self.stop {
                            stop.order = stop.order.or(order);
                            stop.point = reference.map(Point::InPattern);
                        }
                    }
                    "ScheduledStopPointRef" => {
                        if self.in_stop(1) {
                            if let Some(stop) = &mut self.stop {
                                stop.point = reference.map(Point::Stop);
                            }
                        } else if let Some(link) = self.link_around(depth) {
                            link.stop = reference;
                        }
                    }
                    "QuayRef" => {
                        if let Some(link) = self.link_around(depth) {
                            link.quay = reference;
                        }
                    }
                    "StopPlaceRef" => {
                        if let Some(link) = self.link_around(depth) {
                            link.stop_place = reference;
                        }
                    }
                    "StopPointInJourneyPattern" if id.is_some() => self.link = Some(Link::new(depth, id)),
                    "PassengerStopAssignment" => self.link = Some(Link::new(depth, None)),
                    "ScheduledStopPoint" => self.places.extend(id.map(|id| Place { depth, id, at })),
                    "StopPlace" | "Quay" => {
                        self.places.extend(id.map(|id| Place { depth, id: id ^ PLACE, at }));
                    }
                    "Location" => self.location = Some(Location { depth, ..Location::default() }),
                    "Extensions" => self.extension = Some(depth),
                    _ => {}
                }
                None
            }
        };
    }

    /// The link that the element that begins is directly in.
    fn link_around(&mut self, depth: usize) -> Option<&mut Link> {
        self.link.as_mut().filter(|link| link.depth + 1 == depth)
    }

    /// Whether the element that begins is so many levels below the stop.
    fn in_stop(&self, levels: usize) -> bool {
        self.stop.as_ref().is_some_and(|stop| stop.depth + levels == self.starts.len())
    }

    fn text(&mut self, text: &str) {
        if self.field.is_some() {
            self.text.push_str(text);
            // Pieces between comments add up to more than one of them may have.
            if self.text.len() as u64 > limits::TOKEN_BYTES {
                self.field = None;
                self.text.clear();
            }
        }
    }

    fn end(&mut self) {
        let depth = self.starts.len();
        let at = self.starts.pop().unwrap_or_default();
        if let Some(extension) = self.extension {
            if extension == depth {
                self.extension = None;
            }
            return;
        }
        if let Some(field) = self.field.take() {
            self.value(field, depth.saturating_sub(1), at);
            return;
        }
        if self.periods.last().is_some_and(|period| period.depth == depth)
            && let Some(period) = self.periods.pop()
        {
            self.period(&period, at);
        }
        if self.stop.as_ref().is_some_and(|stop| stop.depth == depth)
            && let Some(stop) = self.stop.take()
        {
            self.stop(&stop);
        } else if self.journey.as_ref().is_some_and(|journey| journey.depth == depth) {
            self.journey = None;
        } else if self.location.as_ref().is_some_and(|location| location.depth == depth)
            && let Some(location) = self.location.take()
        {
            self.location(&location, at);
        } else if self.link.as_ref().is_some_and(|link| link.depth == depth) {
            match self.link.take() {
                Some(Link { point: Some(point), stop: Some(stop), .. }) => self.speeds.point(point, stop),
                Some(Link { point: None, stop: Some(stop), stop_place, quay, .. }) => {
                    if let Some(place) = quay.or(stop_place) {
                        self.speeds.stops.assign(stop, place ^ PLACE);
                    }
                }
                _ => {}
            }
        } else if self.places.last().is_some_and(|place| place.depth == depth) {
            self.places.pop();
        }
    }

    /// The text of an element that ended, the depth of the element around it, and where it began.
    fn value(&mut self, field: Field, around: usize, at: u64) {
        let text = std::mem::take(&mut self.text);
        let wrong = match field {
            Field::From | Field::To => {
                let stamp = Stamp::parse(&text);
                if let Some(period) = self.period_around(around) {
                    match field {
                        Field::From => period.from = stamp,
                        _ => period.to = stamp,
                    }
                }
                stamp.is_none().then_some("a date")
            }
            Field::Bits => {
                let bits =
                    day_bits(&text).map(|bits| bits.fold((0, false), |(n, any), bit| (n + 1, any | bit)));
                if let Some(period) = self.period_around(around) {
                    period.bits = bits;
                }
                bits.is_none().then_some("a row of 0 and 1")
            }
            Field::Longitude | Field::Latitude => {
                let degrees = degrees(&text);
                if let Some(location) = &mut self.location {
                    location.broken |= degrees.is_none();
                    match field {
                        Field::Longitude => location.longitude = degrees,
                        _ => location.latitude = degrees,
                    }
                }
                degrees.is_none().then_some("a number")
            }
            Field::Arrival | Field::Departure => {
                let time = time_of_day(&text);
                if let Some(stop) = &mut self.stop {
                    stop.broken |= time.is_none();
                    match field {
                        Field::Arrival => stop.arrival = time,
                        _ => stop.departure = time,
                    }
                }
                time.is_none().then_some("a time of day")
            }
            Field::ArrivalDay | Field::DepartureDay => {
                let days = day_offset(&text);
                if let Some(stop) = &mut self.stop {
                    stop.broken |= days.is_none();
                    let seconds = days.unwrap_or_default() * 86_400;
                    match field {
                        Field::ArrivalDay => stop.arrival_day = seconds,
                        _ => stop.departure_day = seconds,
                    }
                }
                days.is_none().then_some("a number of days")
            }
            Field::Mode => {
                self.speeds.air |= text.trim() == "air";
                None
            }
        };
        if let Some(expected) = wrong {
            self.hit(Rule::ValueInvalid, at, format!("{:?} is not {expected}", shorten(text.trim())));
        }
        // The next text takes the place of this one.
        self.text = text;
    }

    /// The period directly in the element at a depth.
    fn period_around(&mut self, depth: usize) -> Option<&mut Period> {
        if self.periods.last().is_none_or(|period| period.depth != depth) {
            self.periods.push(Period { depth, from: None, to: None, bits: None });
        }
        self.periods.last_mut()
    }

    fn period(&mut self, period: &Period, at: u64) {
        if let (Some(from), Some(to)) = (period.from, period.to) {
            if to.before(from) {
                self.hit(Rule::DatesReversed, at, format!("from {from} to {to}"));
            } else if let Some((bits, _)) = period.bits {
                let days = to.day_from() - from.day_from() + 1;
                if bits != days {
                    let message = format!("{bits} day bits for {days} days, from {from} to {to}");
                    self.hit(Rule::DaysLength, at, message);
                }
            }
        }
        if let Some((bits, false)) = period.bits {
            self.hit(Rule::DaysNone, at, format!("{bits} day bits, none of them 1"));
        }
    }

    fn stop(&mut self, stop: &Stop) {
        let Some(journey) = &mut self.journey else { return };
        if journey.done {
            return;
        }
        if stop.broken {
            journey.done = true;
            return;
        }
        if stop.order.is_some() && stop.order <= journey.order {
            journey.done = true;
            return;
        }
        journey.order = stop.order;
        let arrival = stop.arrival.map(|time| time + stop.arrival_day);
        let departure = stop.departure.map(|time| time + stop.departure_day);
        let mut last = journey.last;
        let mut hit = None;
        for (time, word) in [(arrival, "arrival"), (departure, "departure")] {
            let Some(time) = time else { continue };
            if let Some(before) = last
                && time < before
            {
                let message = format!("{word} {} after {}", show_time(time), show_time(before));
                // Between two stops the clock may change; at one stop it does not.
                let one_stop = word == "departure" && arrival.is_some();
                if one_stop || before - time > 3600 {
                    journey.done = true;
                    hit = Some((Rule::TimeBackwards, message));
                    break;
                }
                hit = Some((Rule::TimeZone, message));
            }
            last = Some(time);
        }
        if let Some(first) = arrival.or(departure) {
            if let (Some(before), None) = (journey.last, &hit) {
                match (journey.at, stop.point) {
                    (Some(Point::Stop(a)), Some(Point::Stop(b))) => {
                        self.speeds.trip((a, b), false, first - before, stop.at);
                    }
                    (Some(Point::InPattern(a)), Some(Point::InPattern(b))) => {
                        self.speeds.trip((a, b), true, first - before, stop.at);
                    }
                    _ => {}
                }
            }
            journey.at = stop.point;
        }
        journey.last = last;
        if let Some((rule, message)) = hit {
            self.hit(rule, stop.at, message);
        }
    }

    fn location(&mut self, location: &Location, at: u64) {
        let (latitude, longitude) = match (location.latitude, location.longitude) {
            (Some(latitude), Some(longitude)) => (latitude, longitude),
            (None, Some(_)) if !location.broken => {
                return self.hit(Rule::LocationInvalid, at, "a longitude without a latitude".into());
            }
            (Some(_), None) if !location.broken => {
                return self.hit(Rule::LocationInvalid, at, "a latitude without a longitude".into());
            }
            _ => return,
        };
        let on_earth = (-90.0..=90.0).contains(&latitude) && (-180.0..=180.0).contains(&longitude);
        if !on_earth || (latitude.abs() < 1e-6 && longitude.abs() < 1e-6) {
            let show = |degrees: f64| shorten(&degrees.to_string()).into_owned();
            let message = format!("latitude {}, longitude {}", show(latitude), show(longitude));
            return self.hit(Rule::LocationInvalid, at, message);
        }
        // `Location` stands in a stop itself, or in its `Centroid`. Deeper ones are of its parts.
        if let Some(place) = self.places.last()
            && location.depth - place.depth <= 2
        {
            self.speeds.stops.place(place.id, Area::new(latitude, longitude, place.at));
        }
    }
}

impl Link {
    fn new(depth: usize, point: Option<u64>) -> Self {
        Self { depth, point, stop: None, stop_place: None, quay: None }
    }
}
