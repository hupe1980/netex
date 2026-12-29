//! The departures of one day, by the hour: `cargo run --release --example departures -- delivery.zip 2027-01-11`
//!
//! The calendar is read first, in a pass of its own, so that the journeys of a whole country can go by without being held.

use std::{collections::BTreeMap, env, error::Error};

use netex::{Calendar, Date, ServiceJourney};

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = env::args().skip(1);
    let (Some(path), Some(day)) = (arguments.next(), arguments.next()) else {
        return Err("give a delivery and a day, such as 2027-01-11".into());
    };
    let day: Date = day.parse()?;

    let calendar = Calendar::read(&path)?;
    let mut hours: BTreeMap<i64, u64> = BTreeMap::new();
    for journey in netex::read::<ServiceJourney>(&path)? {
        let journey = journey?;
        if calendar.runs(&journey, day)?
            && let Some(departure) = journey.times()?.iter().find_map(|stop| stop.departure)
        {
            *hours.entry(departure.seconds().div_euclid(3600)).or_default() += 1;
        }
    }
    for (hour, journeys) in &hours {
        println!("{hour:02}:00  {journeys:>7}");
    }
    println!("{} journeys on {day}", hours.values().sum::<u64>());
    Ok(())
}
