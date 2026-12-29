//! How fast journeys are between their stops, as far as the positions are known.

use std::hash::{Hash, Hasher};

use crate::refs::Map;

/// Kilometres an hour that no vehicle on the ground reaches between two stops. The fastest trains stay below 330.
const ON_THE_GROUND: f64 = 400.0;
const IN_THE_AIR: f64 = 1200.0;

/// Seconds that a trip takes at most. Times are often written in full minutes. The same time at both stops is common for
/// services on demand, and says only that nobody knows.
fn longest(seconds: u32) -> f64 {
    f64::from(if seconds == 0 { 600 } else { seconds.saturating_add(60) })
}

/// A stop place or quay, as opposed to a stop of the timetable. Identifiers are only unique for their kind.
pub(crate) const PLACE: u64 = 0x5D5C_5A56_4E3E_1D3B;

/// Where a stop may be. Several versions of a stop may have several positions, and nobody said which one counts:
/// then it is the area that holds them all, and distances are the shortest possible.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Area {
    south: f32,
    north: f32,
    west: f32,
    east: f32,
    /// The document, and where in it the first object with the position begins.
    pub(crate) from: (usize, u64),
}

impl Area {
    pub(crate) fn new(latitude: f64, longitude: f64, at: u64) -> Self {
        let (latitude, longitude) = (latitude as f32, longitude as f32);
        Self { south: latitude, north: latitude, west: longitude, east: longitude, from: (0, at) }
    }

    fn join(&mut self, other: Self) {
        self.south = self.south.min(other.south);
        self.north = self.north.max(other.north);
        self.west = self.west.min(other.west);
        self.east = self.east.max(other.east);
        self.from = self.from.min(other.from);
    }

    fn kilometres(&self, other: &Self) -> f64 {
        /// The closest two numbers of two ranges.
        fn closest(a: (f32, f32), b: (f32, f32)) -> (f64, f64) {
            let (a, b) = if a.1 < b.0 {
                (a.1, b.0)
            } else if b.1 < a.0 {
                (a.0, b.1)
            } else {
                (a.0.max(b.0), a.0.max(b.0))
            };
            (f64::from(a).to_radians(), f64::from(b).to_radians())
        }
        let latitude = closest((self.south, self.north), (other.south, other.north));
        let longitude = closest((self.west, self.east), (other.west, other.east));
        let half = |(a, b): (f64, f64)| ((b - a) / 2.0).sin().powi(2);
        let angle = half(latitude) + latitude.0.cos() * latitude.1.cos() * half(longitude);
        12_742.0 * angle.sqrt().min(1.0).asin()
    }

    /// Seconds a clock is set back on the way, at most. To the west, local times fall behind by an hour for each zone,
    /// and a border between zones may be anywhere.
    fn set_back(&self, other: &Self) -> f64 {
        let degrees = f64::from(self.east - other.west);
        if degrees > 0.0 { (degrees / 15.0).ceil() * 3600.0 } else { 0.0 }
    }
}

fn join(areas: &mut Map<u64, Area>, id: u64, area: Area) {
    areas.entry(id).and_modify(|known| known.join(area)).or_insert(area);
}

/// Positions of stops.
#[derive(Default)]
pub(crate) struct Stops {
    /// As stated, for stops of the timetable and for places.
    stated: Map<u64, Area>,
    /// Stops of the timetable and the places they are assigned to.
    assigned: Vec<(u64, u64)>,
}

impl Stops {
    pub(crate) fn place(&mut self, id: u64, area: Area) {
        join(&mut self.stated, id, area);
    }

    pub(crate) fn assign(&mut self, stop: u64, place: u64) {
        self.assigned.push((stop, place));
    }

    pub(crate) fn len(&self) -> usize {
        self.stated.len() + self.assigned.len()
    }

    /// Adds the stops of a document.
    pub(crate) fn extend(&mut self, other: Self, document: usize) {
        for (id, mut area) in other.stated {
            area.from.0 = document;
            join(&mut self.stated, id, area);
        }
        self.assigned.extend(other.assigned);
    }

    /// The position of each stop: its own, or else that of its places.
    fn known(&self) -> Map<u64, Area> {
        let mut known = Map::default();
        for (stop, place) in &self.assigned {
            if !self.stated.contains_key(stop)
                && let Some(area) = self.stated.get(place)
            {
                join(&mut known, *stop, *area);
            }
        }
        known.extend(self.stated.iter().map(|(id, area)| (*id, *area)));
        known
    }
}

/// From one stop to the next.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Trip {
    from: u64,
    to: u64,
    seconds: u32,
}

impl Hash for Trip {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let seconds = u64::from(self.seconds).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        state.write_u64(self.from.rotate_left(23) ^ self.to ^ seconds);
    }
}

/// The journeys that make a trip.
#[derive(Clone, Copy)]
pub(crate) struct Made {
    count: u64,
    /// The document, and where in it the first of them arrives.
    first: (usize, u64),
    /// Among them may be flights.
    air: bool,
}

pub(crate) type Trips = Map<Trip, Made>;

fn add(trips: &mut Trips, trip: Trip, made: Made) {
    let all = trips.entry(trip).or_insert(Made { count: 0, ..made });
    all.count += made.count;
    all.first = all.first.min(made.first);
    all.air |= made.air;
}

/// Adds the trips that a document left open.
pub(crate) fn extend(trips: &mut Trips, other: Trips, document: usize) {
    for (trip, mut made) in other {
        made.first.0 = document;
        add(trips, trip, made);
    }
}

/// Two stops, and the journeys that are too fast between them, in any direction.
pub(crate) struct Fast {
    pub(crate) count: u64,
    pub(crate) first: (usize, u64),
    /// Of the fastest.
    pub(crate) kilometres: f64,
    pub(crate) seconds: u32,
    pub(crate) stops: [Area; 2],
}

impl Fast {
    /// A total order, so that it does not matter in which the documents were read.
    fn rank(&self) -> (u64, u32, [(usize, u64); 2]) {
        let speed = self.kilometres / longest(self.seconds);
        (speed.to_bits(), self.seconds, self.stops.map(|stop| stop.from))
    }
}

pub(crate) type Pairs = Map<[u64; 2], Fast>;

/// Adds two stops to those already found.
pub(crate) fn add_pair(pairs: &mut Pairs, pair: [u64; 2], fast: Fast) {
    match pairs.entry(pair) {
        std::collections::hash_map::Entry::Vacant(entry) => {
            entry.insert(fast);
        }
        std::collections::hash_map::Entry::Occupied(mut entry) => {
            let all = entry.get_mut();
            let (count, first) = (all.count + fast.count, all.first.min(fast.first));
            if fast.rank() > all.rank() {
                *all = fast;
            }
            (all.count, all.first) = (count, first);
        }
    }
}

/// Judges the trips between stops whose positions are known, and gives back the others.
pub(crate) fn judge(trips: Trips, stops: &Stops, pairs: &mut Pairs) -> Trips {
    let known = if trips.is_empty() { Map::default() } else { stops.known() };
    let mut open = Trips::default();
    for (trip, made) in trips {
        let (Some(from), Some(to)) = (known.get(&trip.from), known.get(&trip.to)) else {
            open.insert(trip, made);
            continue;
        };
        let kilometres = from.kilometres(to);
        let hours = (longest(trip.seconds) + from.set_back(to)) / 3600.0;
        if kilometres / hours <= if made.air { IN_THE_AIR } else { ON_THE_GROUND } {
            continue;
        }
        let mut stops = [*from, *to];
        stops.sort_unstable_by_key(|stop| stop.from);
        let pair = [trip.from.min(trip.to), trip.from.max(trip.to)];
        let Made { count, first, .. } = made;
        add_pair(pairs, pair, Fast { count, first, kilometres, seconds: trip.seconds, stops });
    }
    open
}

/// What one document says about stops and the trips between them.
#[derive(Default)]
pub(crate) struct Speeds {
    pub(crate) stops: Stops,
    /// The stop of each point in a journey pattern; `None` if there are several.
    points: Map<u64, Option<u64>>,
    /// Between stops, and between points in journey patterns.
    trips: Trips,
    at_points: Trips,
    /// The document has flights.
    pub(crate) air: bool,
}

impl Speeds {
    pub(crate) fn point(&mut self, point: u64, stop: u64) {
        let known = self.points.entry(point).or_insert(Some(stop));
        if *known != Some(stop) {
            *known = None;
        }
    }

    /// One journey from one stop to the next. Both are points in a journey pattern, or neither.
    pub(crate) fn trip(&mut self, (from, to): (u64, u64), at_points: bool, seconds: i64, at: u64) {
        let Ok(seconds) = u32::try_from(seconds) else { return };
        if from != to {
            let trips = if at_points { &mut self.at_points } else { &mut self.trips };
            add(trips, Trip { from, to, seconds }, Made { count: 1, first: (0, at), air: false });
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.stops.len() + self.points.len() + self.trips.len() + self.at_points.len()
    }

    /// Judges what the document can say on its own. What it leaves open are the trips, or if it has none, the stops,
    /// which others may need.
    pub(crate) fn settle(mut self, pairs: &mut Pairs) -> (Trips, Stops) {
        for (trip, made) in std::mem::take(&mut self.at_points) {
            let stop = |point| self.points.get(&point).copied().flatten();
            if let (Some(from), Some(to)) = (stop(trip.from), stop(trip.to))
                && from != to
            {
                add(&mut self.trips, Trip { from, to, ..trip }, made);
            }
        }
        for made in self.trips.values_mut() {
            made.air = self.air;
        }
        if self.trips.is_empty() {
            return (Trips::default(), self.stops);
        }
        (judge(self.trips, &self.stops, pairs), Stops::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_are_the_shortest_possible() {
        let bern = Area::new(46.949, 7.439, 0);
        let mut zurich = Area::new(47.378, 8.540, 0);
        assert!((bern.kilometres(&zurich) - 95.5).abs() < 0.5, "{}", bern.kilometres(&zurich));
        zurich.join(Area::new(46.0, 7.0, 0));
        assert!(bern.kilometres(&zurich) < 0.01, "somewhere between them");
        assert!((Area::new(0.0, 179.0, 0).kilometres(&Area::new(0.0, -179.0, 0)) - 222.0).abs() < 1.0);
        let pole = Area::new(90.0, 0.0, 0);
        assert!(pole.kilometres(&Area::new(90.0, 120.0, 0)) < 0.01, "every longitude meets at the pole");
    }

    #[test]
    fn clocks_are_set_back_to_the_west() {
        let (paris, london, new_york) =
            (Area::new(48.9, 2.4, 0), Area::new(51.5, -0.1, 0), Area::new(40.6, -73.8, 0));
        let hours = |a: Area, b: Area| (a.set_back(&b) / 3600.0) as u8;
        assert_eq!((hours(paris, london), hours(london, paris), hours(paris, new_york)), (1, 0, 6));
    }
}
