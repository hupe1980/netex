//! Any bytes as a document to read: what is written out again reads as the same, and every value has an answer.
#![no_main]

use netex::{
    AvailabilityCondition, Calendar, DayTypeAssignment, Element, OperatingPeriod, ServiceJourney,
    ServiceJourneyPattern, StopPlace,
};

const HEAD: &str = "<PublicationDelivery xmlns=\"http://www.netex.org.uk/netex\">";

fn path() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("netex-fuzz-read-{}.xml", std::process::id()))
}

fn read(content: &[u8]) -> Vec<Result<Element, netex::Error>> {
    std::fs::write(path(), content).unwrap();
    netex::read(path()).unwrap().collect()
}

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let mut document = Vec::new();
    if !data.starts_with(b"<P") && !data.starts_with(b"<?") {
        document.extend_from_slice(HEAD.as_bytes());
    }
    document.extend_from_slice(data);
    if !document.ends_with(b"</PublicationDelivery>") {
        document.extend_from_slice(b"</PublicationDelivery>");
    }
    let elements = read(&document);
    if let Ok(calendar) = Calendar::read(path()) {
        for journey in elements.iter().flatten().filter_map(|element| element.to::<ServiceJourney>()) {
            // Both answers agree on every day.
            if let Ok(dates) = calendar.dates(&journey) {
                assert!(dates.is_sorted() && dates.iter().all(|day| calendar.runs(&journey, *day).unwrap()));
            }
        }
    }
    let faults = elements.iter().filter(|element| element.is_err()).count();
    assert!(faults <= 1 && elements[..elements.len().saturating_sub(1)].iter().all(Result::is_ok));
    // A frame without a fault is always there at the end.
    assert!(!elements.is_empty());
    // The whole again, as objects of a list. A frame in a list is taken apart again, so it is left out.
    let objects: Vec<String> = elements
        .iter()
        .flatten()
        .filter(|element| {
            !element.tag().ends_with("Frame")
                && !["ServiceCalendar", "PublicationDelivery"].contains(&element.tag())
        })
        .map(ToString::to_string)
        .collect();
    let again = read(
        format!(
            "{HEAD}<ServiceFrame><lines>{}</lines></ServiceFrame></PublicationDelivery>",
            objects.concat()
        )
        .as_bytes(),
    );
    assert_eq!(again.len(), objects.len() + 2, "{:?}", again.last());
    for (first, second) in objects.iter().zip(&again) {
        assert_eq!(*first, second.as_ref().unwrap().to_string());
    }
    for element in elements.iter().flatten() {
        let _ = element.to::<ServiceJourney>().map(|journey| journey.times());
        let _ = element.to::<OperatingPeriod>().map(|period| period.dates());
        let _ = element.to::<AvailabilityCondition>().map(|condition| condition.dates());
        let _ = element
            .to::<DayTypeAssignment>()
            .map(|assignment| (assignment.date(), assignment.is_available()));
        let _ = element.to::<ServiceJourneyPattern>().map(|pattern| pattern.stops().len());
        let _ = element.to::<StopPlace>().map(|place| (place.location(), place.quays().len()));
    }
});
