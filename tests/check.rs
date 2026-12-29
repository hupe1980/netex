//! Every rule from both sides, and every kind of delivery.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::ops::ControlFlow;

use common::{Folder, archive, data, document};
use netex::{Check, Error, Report, Rule, Severity};

fn check(documents: &[&str]) -> Report {
    let folder = Folder::new();
    // A delivery without any object is no delivery.
    folder.write("object.xml", document(r#"<Network id="object"/>"#));
    for (index, content) in documents.iter().enumerate() {
        folder.write(&format!("{index}.xml"), document(content));
    }
    netex::check(&folder.0).unwrap()
}

/// The rules with their numbers of findings.
fn found(report: &Report) -> Vec<(Rule, u64)> {
    report.rules.iter().map(|rule| (rule.rule, rule.count)).collect()
}

#[track_caller]
fn finds(documents: &[&str], rule: Rule, message: &str) -> Report {
    let report = check(documents);
    assert_eq!(found(&report), [(rule, 1)], "{report}");
    assert_eq!(report.rules[0].findings[0].message, message);
    assert_eq!(report.accepted, rule.severity() != Severity::Error);
    report
}

#[track_caller]
fn clean(documents: &[&str]) {
    let report = check(documents);
    assert!(report.accepted && report.rules.is_empty(), "{report}");
}

#[test]
fn the_examples_show_every_rule_and_none() {
    let good = netex::check(data("good")).unwrap();
    assert!(good.accepted && good.rules.is_empty(), "{good}");
    assert_eq!((good.documents, good.objects, good.references), (2, 20, 9), "{good}");

    let broken = netex::check(data("broken")).unwrap();
    let mut rules: Vec<Rule> = broken.rules.iter().map(|rule| rule.rule).collect();
    assert!(broken.rules.iter().all(|rule| rule.count == 1), "{broken}");
    assert!(broken.rules.is_sorted_by_key(|rule| std::cmp::Reverse(rule.severity)));
    rules.sort_unstable();
    assert_eq!(rules, Rule::ALL);
    // Each comment in the file names what follows it.
    let text = std::fs::read_to_string(data("broken/line-1.xml")).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    for rule in broken.rules.iter().filter(|rule| rule.rule != Rule::Unreadable) {
        let place = &rule.findings[0].place;
        assert_eq!(place.document, "line-1.xml");
        assert_eq!(lines[place.line as usize - 2].trim(), format!("<!-- {} -->", rule.rule));
        assert!(
            lines[place.line as usize - 1][place.column as usize - 1..].starts_with(&place.tag),
            "{place:?}"
        );
    }
}

#[test]
fn a_reference_with_a_version_needs_its_object() {
    let report = finds(&[r#"<Line id="l"/><LineRef ref="x" version="1"/>"#], Rule::RefMissing, "no object x");
    let place = &report.rules[0].findings[0].place;
    assert_eq!((place.document.as_str(), place.line, place.column), ("0.xml", 2, 15));
    assert_eq!(place.tag, r#"<LineRef ref="x" version="1"/>"#);

    finds(
        &[r#"<LineRef ref="" version="1"/>"#],
        Rule::RefMissing,
        "no object without a name: `ref` is empty",
    );
    clean(&[r#"<Line id="x" version="1"/><LineRef ref="x" version="1"/>"#]);
    clean(&[r#"<LineRef ref="x" version="1"/><Line id="x" version="1"/>"#]);
    clean(&[r#"<LineRef ref="x" version="any"/><Line id="x" version="1"/>"#]);
    clean(&[r#"<LineRef ref="x" version="1"/><Line id="x" version="any"/>"#]);
    clean(&[r#"<LineRef ref="x" version="1"/><Line id="x"/>"#]);
    clean(&[r#"<LineRef ref="a&amp;b" version="1"/><Line id="a&#38;b" version="1"/>"#]);
    clean(&[r#"<TypeOfFrameRef ref="epip:EU_PI_STOP" version="1"/>"#]);
}

#[test]
fn a_reference_names_a_version_that_is_there() {
    let line = r#"<Line id="x" version="1"/>"#;
    let reference = r#"<LineRef ref="x" version="2"/>"#;
    finds(&[&format!("{line}{reference}")], Rule::RefVersion, "no object x in version 2");
    finds(&[line, reference], Rule::RefVersion, "no object x in version 2");
    clean(&[&format!(r#"{line}<Line id="x" version="2"/>{reference}"#)]);
}

#[test]
fn a_reference_into_another_index_is_external() {
    let line = r#"<Line id="x" version="1"/>"#;
    let message = "x is defined in another document";
    finds(&[line, r#"<LineRef ref="x" version="1"/>"#], Rule::RefOutside, message);
    clean(&[line, r#"<LineRef ref="x" versionRef="1"/>"#]);
    clean(&[line, r#"<LineRef ref="x"/>"#]);
}

#[test]
fn an_external_reference_may_lead_nowhere() {
    finds(&[r#"<LineRef ref="x" versionRef="7"/>"#], Rule::RefExternal, "no object x in version 7");
    finds(&[r#"<LineRef ref="x"/>"#], Rule::RefExternal, "no object x");
}

#[test]
fn references_to_one_object_are_one_finding() {
    let reference = r#"<LineRef ref="x" version="1"/>"#;
    let other = r#"<LineRef ref="y" version="1"/>"#;
    let report = check(&[other, &reference.repeat(3), &reference.repeat(2)]);
    let rule = &report.rules[0];
    assert_eq!((rule.count, rule.occurrences), (2, 6));
    let [first, second] = &rule.findings[..] else { panic!("{report}") };
    assert_eq!((first.message.as_str(), first.occurrences), ("no object x", 5), "the most frequent first");
    assert_eq!((first.place.document.as_str(), first.place.column), ("1.xml", 1), "where it is first");
    assert_eq!(second.occurrences, 1);
}

#[test]
fn passing_times_are_known_in_their_document_only() {
    let time = r#"<TimetabledPassingTime id="t" version="1"/>"#;
    let reference = r#"<TimetabledPassingTimeRef ref="t" version="1"/>"#;
    clean(&[&format!("{time}{reference}")]);
    let report = check(&[time, reference]);
    assert!(report.rules.is_empty(), "never called missing");
    assert_eq!(report.unchecked_references, 1);
    assert!(report.to_string().contains("1 reference to passing times"));
}

#[test]
fn an_object_is_defined_once() {
    let line = r#"<Line id="x" version="1"/>"#;
    finds(&[&line.repeat(2)], Rule::IdDuplicate, "x in version 1 was defined before");
    clean(&[line, line]);
    clean(&[&format!(r#"{line}<Line id="x" version="2"/><Route id="x" version="1"/>"#)]);
    clean(&[r#"<Line id="x"/><Line id="x"/>"#]);
    clean(&[r#"<Line id="" version="1"/><Line id="" version="1"/>"#]);
    // Up to NeTEx 1.3 the order is part of the key; Switzerland's timetable makes use of it.
    clean(&[
        r#"<NoticeAssignment id="n" version="any" order="1"/><NoticeAssignment id="n" version="any" order="2"/>"#,
    ]);
}

fn period(from: &str, to: &str, bits: &str) -> String {
    format!(
        "<UicOperatingPeriod id=\"p\"><FromDate>{from}</FromDate><ToDate>{to}</ToDate>\
         <ValidDayBits>{bits}</ValidDayBits></UicOperatingPeriod>"
    )
}

#[test]
fn there_is_a_bit_for_each_day() {
    finds(
        &[&period("2026-12-14", "2026-12-20", "111111")],
        Rule::DaysLength,
        "6 day bits for 7 days, from 2026-12-14 to 2026-12-20",
    );
    clean(&[&period("2026-12-14", "2026-12-20", "1111111")]);
    clean(&[&period("2026-12-14T00:00:00", "2026-12-20T23:59:59", "111 1111")]);
    clean(&[&period("2027-02-28", "2027-03-01", "11")]);
    clean(&[&period("2028-02-28", "2028-03-01", "111")]);
    clean(&[&period("2026-12-14", "2026-12-14", "1")]);
    // Local midnight in UTC, as Belgium writes it.
    clean(&[&period("2026-12-13T23:00:00Z", "2026-12-19T23:00:00Z", "1111111")]);
    // An evening elsewhere is still that evening.
    clean(&[&period("2026-12-14T00:00:00+01:00", "2026-12-20T23:00:00+01:00", "1111111")]);
}

#[test]
fn a_value_is_what_the_standard_calls_one() {
    let stop = |content: &str| journey(&format!("<TimetabledPassingTime>{content}</TimetabledPassingTime>"));
    for (content, message) in [
        (period("soon", "2026-12-20", "1"), "\"soon\" is not a date"),
        (period("2026-02-29", "2026-12-20", "1"), "\"2026-02-29\" is not a date"),
        (period("2026-12-14", "2026-12-15", "1x"), "\"1x\" is not a row of 0 and 1"),
        (stop("<ArrivalTime>25:10:00</ArrivalTime>"), "\"25:10:00\" is not a time of day"),
        (stop("<DepartureTime/>"), "\"\" is not a time of day"),
        (stop("<ArrivalDayOffset>one</ArrivalDayOffset>"), "\"one\" is not a number of days"),
        (
            "<Location><Longitude>9</Longitude><Latitude>53,5</Latitude></Location>".into(),
            "\"53,5\" is not a number",
        ),
    ] {
        finds(&[&content], Rule::ValueInvalid, message);
    }
    // Nothing is concluded from a time that is unknown.
    let offset = "<ArrivalTime>00:05:00</ArrivalTime><ArrivalDayOffset>x</ArrivalDayOffset>";
    let stops = format!("{}<TimetabledPassingTime>{offset}</TimetabledPassingTime>", passing("", "23:55:00"));
    finds(&[&journey(&stops)], Rule::ValueInvalid, "\"x\" is not a number of days");
}

#[test]
fn an_extension_may_hold_anything() {
    let own = r#"<Line id="x" version="1"/><Line id="x" version="1"/><LineRef ref="y" version="1"/>
                 <FromDate>soon</FromDate><Location><Longitude>0</Longitude><Latitude>0</Latitude></Location>"#;
    clean(&[&format!("<Extensions>{own}</Extensions>")]);
    clean(&[&format!(r#"<Extensions>{own}</Extensions><LineRef ref="x" version="1"/>"#)]);
    let after = format!(r#"<Extensions>{own}<Extensions/></Extensions><LineRef ref="z" version="1"/>"#);
    finds(&[&after], Rule::RefMissing, "no object z");
}

/// Two stops, each as `kind`, and one journey between them.
fn ride(kind: &str, from: (f64, f64), to: (f64, f64), departure: &str, arrival: &str) -> String {
    let location = |(latitude, longitude): (f64, f64)| {
        format!("<Location><Longitude>{longitude}</Longitude><Latitude>{latitude}</Latitude></Location>")
    };
    let mut stops = String::new();
    for (id, at) in [("a", from), ("b", to)] {
        stops += &match kind {
            "ScheduledStopPoint" => format!("<{kind} id='{id}'>{}</{kind}>", location(at)),
            _ => format!(
                "<ScheduledStopPoint id='{id}'/><{kind} id='{id}'><Centroid>{}</Centroid></{kind}>\
                 <PassengerStopAssignment><ScheduledStopPointRef ref='{id}'/><{kind}Ref ref='{id}'/>\
                 </PassengerStopAssignment>",
                location(at)
            ),
        };
    }
    format!("{stops}\n{}", trip(departure, arrival))
}

fn trip(departure: &str, arrival: &str) -> String {
    format!(
        "<ServiceJourney id='j'><calls><Call><ScheduledStopPointRef ref='a'/><Departure><Time>{departure}</Time>\
         </Departure></Call><Call><ScheduledStopPointRef ref='b'/><Arrival><Time>{arrival}</Time></Arrival></Call>\
         </calls></ServiceJourney>"
    )
}

const HAMBURG: (f64, f64) = (53.55, 9.99);
const BERLIN: (f64, f64) = (52.52, 13.40);
const LONDON: (f64, f64) = (51.51, -0.13);

#[test]
fn a_journey_is_no_faster_than_a_train() {
    for kind in ["ScheduledStopPoint", "Quay", "StopPlace"] {
        let message = format!("255 km in 30 minutes between {kind} a and {kind} b");
        finds(&[&ride(kind, HAMBURG, BERLIN, "08:00:00", "08:30:00")], Rule::TooFast, &message);
        clean(&[&ride(kind, HAMBURG, BERLIN, "08:00:00", "08:40:00")]);
    }
    // To the west the clock is behind: this takes 80 minutes, not 20.
    clean(&[&ride("Quay", BERLIN, HAMBURG, "08:00:00", "08:20:00")]);
    let flight = ride("Quay", HAMBURG, LONDON, "08:00:00", "08:25:00");
    clean(&[&format!("<Line><TransportMode>air</TransportMode></Line>{flight}")]);
    // On demand, nobody knows the time at each stop.
    clean(&[&ride("Quay", HAMBURG, (53.60, 9.90), "08:00:00", "08:00:00")]);
}

#[test]
fn speed_needs_two_positions() {
    let ride = ride("ScheduledStopPoint", HAMBURG, BERLIN, "08:00:00", "08:05:00");
    let (stops, journeys) = ride.split_once('\n').unwrap();
    // The stops may be in a document of their own.
    let report = check(&[journeys, stops, journeys]);
    let rule = &report.rules[0];
    assert_eq!((rule.rule, rule.count, rule.occurrences), (Rule::TooFast, 1, 2), "{report}");
    assert_eq!(rule.findings[0].place.document, "0.xml");
    assert_eq!(found(&check(&[journeys])), [(Rule::RefExternal, 2)]);
    // Of several positions, the nearest counts.
    let second = stops.replace("52.52", "53.5").replace("13.4", "10.1").replace("id='", "version='2' id='");
    clean(&[&format!("{stops}{second}{journeys}")]);
    // Passing times name points in a journey pattern, wherever that is.
    let points = "<StopPointInJourneyPattern id='1'><ScheduledStopPointRef ref='a'/></StopPointInJourneyPattern>\
                  <StopPointInJourneyPattern id='2'><ScheduledStopPointRef ref='b'/></StopPointInJourneyPattern>";
    let at = |point: u8, times: &str| {
        let time = format!("<StopPointInJourneyPatternRef ref='{point}'/>{times}");
        format!("<TimetabledPassingTime>{time}</TimetabledPassingTime>")
    };
    let times =
        at(1, "<DepartureTime>08:00:00</DepartureTime>") + &at(2, "<ArrivalTime>08:05:00</ArrivalTime>");
    let message = "255 km in 5 minutes between ScheduledStopPoint a and ScheduledStopPoint b";
    finds(&[&format!("{stops}{}{points}", journey(&times))], Rule::TooFast, message);
}

#[test]
fn some_day_is_set() {
    finds(&[&period("2026-12-14", "2026-12-15", "00")], Rule::DaysNone, "2 day bits, none of them 1");
    finds(&["<X><ValidDayBits/></X>"], Rule::DaysNone, "0 day bits, none of them 1");
}

#[test]
fn a_period_begins_before_it_ends() {
    let valid = |from: &str, to: &str| {
        format!("<ValidBetween><FromDate>{from}</FromDate><ToDate>{to}</ToDate></ValidBetween>")
    };
    finds(&[&valid("2026-12-20", "2026-12-14")], Rule::DatesReversed, "from 2026-12-20 to 2026-12-14");
    clean(&[&valid("2026-12-14", "2026-12-14")]);
    clean(&[&valid("2026-12-14T01:00:00+01:00", "2026-12-14T00:00:00Z")]);
    // Dates of an outer element are not those of an inner one.
    clean(&[
        "<A><FromDate>2026-12-14</FromDate><B><ToDate>2020-01-01</ToDate></B><ToDate>2026-12-20</ToDate></A>",
    ]);
}

fn journey(stops: &str) -> String {
    format!("<ServiceJourney><passingTimes>{stops}</passingTimes></ServiceJourney>")
}

fn passing(arrival: &str, departure: &str) -> String {
    let element = |name: &str, value: &str| {
        if value.is_empty() { String::new() } else { format!("<{name}>{value}</{name}>") }
    };
    let times = element("ArrivalTime", arrival) + &element("DepartureTime", departure);
    format!("<TimetabledPassingTime>{times}</TimetabledPassingTime>")
}

#[test]
fn a_journey_goes_forward_in_time() {
    let stops =
        |stops: &[(&str, &str)]| journey(&stops.iter().map(|(a, d)| passing(a, d)).collect::<String>());
    let midnight = stops(&[("", "23:55:00"), ("00:05:00", "")]);
    finds(&[&midnight], Rule::TimeBackwards, "arrival 00:05:00 after 23:55:00");
    let one_stop = stops(&[("10:05:00", "10:04:00")]);
    finds(&[&one_stop], Rule::TimeBackwards, "departure 10:04:00 after 10:05:00");
    let border = stops(&[("", "13:28:00"), ("13:15:00", "13:18:00"), ("14:00:00", "")]);
    finds(&[&border], Rule::TimeZone, "arrival 13:15:00 after 13:28:00");
    let gone = stops(&[("", "13:28:00"), ("13:15:00", "13:18:00"), ("10:00:00", "")]);
    assert_eq!(found(&check(&[&gone])), [(Rule::TimeBackwards, 1), (Rule::TimeZone, 1)]);
    clean(&[&stops(&[("", "10:00:00"), ("10:00:00", "10:00:00"), ("", ""), ("10:30:00", "")])]);
    clean(&[&(stops(&[("", "10:00:00")]) + &stops(&[("", "09:00:00")]))]);
    let offset = midnight.replace("</ArrivalTime>", "</ArrivalTime><ArrivalDayOffset>1</ArrivalDayOffset>");
    clean(&[&offset]);
}

#[test]
fn only_the_times_of_the_stop_itself_count() {
    let call = |order: u8, arrival: &str, departure: &str| {
        format!(
            "<Call order=\"{order}\"><Arrival><Time>{arrival}</Time><JourneyMeetingView><ConnectingJourneyView>\
             <DepartureTime>01:00:00</DepartureTime></ConnectingJourneyView></JourneyMeetingView></Arrival>\
             <Departure><Time>{departure}</Time></Departure></Call>"
        )
    };
    let calls = |calls: &str| format!("<ServiceJourney><calls>{calls}</calls></ServiceJourney>");
    clean(&[&calls(&(call(1, "10:00:00", "10:05:00") + &call(2, "11:00:00", "11:05:00")))]);
    // Not written in the order of the way: nothing can be said.
    clean(&[&calls(&(call(2, "11:00:00", "11:05:00") + &call(1, "08:00:00", "08:05:00")))]);
    let wrong = calls(&(call(1, "10:00:00", "10:05:00") + &call(2, "08:00:00", "08:05:00")));
    finds(&[&wrong], Rule::TimeBackwards, "arrival 08:00:00 after 10:05:00");
    let passing = |order: u8, time: &str| {
        let stop = passing("", time);
        stop.replace("<Dep", &format!("<StopPointInJourneyPatternRef ref=\"p\" order=\"{order}\"/><Dep"))
    };
    let points = r#"<StopPointInJourneyPattern id="p"/>"#;
    clean(&[&format!("{points}{}", journey(&(passing(2, "11:00:00") + &passing(1, "08:00:00"))))]);
}

#[test]
fn a_position_is_on_the_earth() {
    let at = |latitude: &str, longitude: &str| {
        format!("<Location><Longitude>{longitude}</Longitude><Latitude>{latitude}</Latitude></Location>")
    };
    for (latitude, longitude, message) in [
        ("0", "0.0", "latitude 0, longitude 0"),
        ("90.1", "9", "latitude 90.1, longitude 9"),
        ("53", "-180.5", "latitude 53, longitude -180.5"),
    ] {
        finds(&[&at(latitude, longitude)], Rule::LocationInvalid, message);
    }
    clean(&[&(at("90", "180") + &at("-90", "-180") + &at("0", "9.4") + &at(" 53.5\n", "10"))]);
    clean(&["<Location><pos>3565456.7 5934567.1</pos></Location>"]);
    let half = "<Location><Latitude>53</Latitude></Location>";
    finds(&[half], Rule::LocationInvalid, "a latitude without a longitude");
}

#[test]
fn a_document_is_a_publication_delivery() {
    for (content, message) in [
        ("<Line/>".to_owned(), "the root element is <Line>, not <PublicationDelivery>"),
        (
            "<PublicationDelivery/>".into(),
            "<PublicationDelivery> is not in the namespace http://www.netex.org.uk/netex",
        ),
    ] {
        let folder = Folder::with(&[("a.xml", content)]);
        let report = netex::check(&folder.0).unwrap();
        assert!(!report.accepted);
        assert_eq!(report.rules[0].findings[0].message, message);
    }
    let prefixed = "<n:PublicationDelivery xmlns:n='http://www.netex.org.uk/netex'><n:LineRef ref='x' version='1'/>\
                    </n:PublicationDelivery>";
    let folder = Folder::with(&[("a.xml", prefixed)]);
    assert_eq!(found(&netex::check(&folder.0).unwrap()), [(Rule::RefMissing, 1)]);
}

#[test]
fn an_unread_document_does_not_hide_the_others() {
    let folder = Folder::with(&[
        ("a.xml", document(r#"<LineRef ref="x" version="1"/>"#)),
        ("b.xml", document("<Line id='y'>")),
        ("c.xml", document("<Line id='y'/>")),
    ]);
    let report = netex::check(&folder.0).unwrap();
    assert_eq!(found(&report), [(Rule::Unreadable, 1), (Rule::RefMissing, 1)]);
    assert_eq!(report.documents, 2);
    assert_eq!(report.rules[0].findings[0].place.document, "b.xml");
    assert!(report.to_string().contains("Some documents could not be read to the end."));
}

#[test]
fn files_folders_and_archives_are_deliveries() {
    let line = document(r#"<Line id="x" version="1"/>"#);
    let reference = document(r#"<LineRef ref="x" versionRef="1"/>"#);
    let members = [
        ("deep/er/line.XML", line.as_bytes()),
        ("ref.xml", reference.as_bytes()),
        ("readme.txt", b"hello"),
        ("__MACOSX/._line.xml", b"\0"),
    ];
    let folder = Folder::with(&members);
    let expected = netex::check(&folder.0).unwrap();
    assert!(expected.accepted && expected.rules.is_empty(), "{expected}");
    assert_eq!(expected.documents, 2);
    assert_eq!(expected.left_out, ["__MACOSX/._line.xml", "readme.txt"]);

    let zip = Folder::with(&[("delivery.zip", archive(&members))]);
    assert_eq!(netex::check(zip.0.join("delivery.zip")).unwrap(), expected);

    let one = netex::check(folder.0.join("ref.xml")).unwrap();
    assert_eq!((one.documents, found(&one)), (1, vec![(Rule::RefExternal, 1)]));
}

#[test]
fn a_delivery_without_a_document_is_no_verdict() {
    let folder = Folder::with(&[("readme.txt", "hello")]);
    assert!(matches!(netex::check(&folder.0), Err(Error::Empty { .. })));
    assert!(matches!(netex::check(folder.0.join("missing")), Err(Error::Open { .. })));
    let zip = Folder::with(&[("delivery.zip", archive(&[("readme.txt", "hello")]))]);
    assert!(matches!(netex::check(zip.0.join("delivery.zip")), Err(Error::Empty { .. })));
    let nothing = Folder::with(&[("a.xml", document("<dataObjects/>"))]);
    assert!(matches!(netex::check(&nothing.0), Err(Error::Empty { .. })), "nothing was checked");
}

#[test]
fn rules_can_be_allowed_and_denied() {
    let folder = Folder::with(&[
        ("a.xml", document(r#"<Line id="x" version="1"/><LineRef ref="y" version="1"/>"#)),
        ("b.xml", document(r#"<LineRef ref="x" version="1"/>"#)),
    ]);
    let allowed = Check::new().allow(Rule::RefMissing).run(&folder.0).unwrap();
    assert!(allowed.accepted);
    assert_eq!((allowed.rules[0].allowed, allowed.rules[0].count), (true, 1), "still reported");
    let denied = Check::new().allow(Rule::RefMissing).deny(Rule::RefOutside).run(&folder.0).unwrap();
    assert!(!denied.accepted);
    assert!(denied.rules.iter().all(|rule| rule.severity == Severity::Error));
    let unreadable = Check::new().allow(Rule::Unreadable).run(&folder.0);
    assert!(matches!(unreadable, Err(Error::NotAllowable(Rule::Unreadable))));
    let unreadable = Check::new().allow_up_to(Rule::Unreadable, 1).run(&folder.0);
    assert!(matches!(unreadable, Err(Error::NotAllowable(Rule::Unreadable))));
}

#[test]
fn a_number_of_findings_can_be_allowed() {
    let references =
        r#"<LineRef ref="x" version="1"/><LineRef ref="y" version="1"/><QuayRef ref="z" version="1"/>"#;
    let folder = Folder::with(&[
        ("a.xml", document(references)),
        ("b.xml", document(r#"<Line id="l" version="1"/>"#)),
        ("c.xml", document(r#"<LineRef ref="l" version="1"/>"#)),
    ]);
    let run = |missing, outside| {
        let check = Check::new().allow_up_to(Rule::RefMissing, missing);
        check.allow_up_to(Rule::RefOutside, outside).run(&folder.0).unwrap()
    };
    let report = run(3, 1);
    assert!(report.accepted && report.rules.iter().all(|rule| rule.allowed), "{report}");
    assert_eq!(report.rules[0].allowed_up_to, Some(3));
    assert_eq!(report.rules[0].elements, [("LineRef".into(), 2), ("QuayRef".into(), 1)]);
    let report = run(2, 1);
    assert!(!report.accepted && report.to_string().contains("(3 are more than the 2 allowed)"), "{report}");
    // More than allowed is not accepted, even of a warning.
    let report = run(3, 0);
    assert!(!report.accepted);
    let first = &report.rules[0];
    assert_eq!(
        (first.rule, first.severity),
        (Rule::RefOutside, Severity::Error),
        "what is not accepted first"
    );
}

#[test]
fn a_report_does_not_depend_on_threads_or_examples() {
    let folder = Folder::new();
    for index in 0..40 {
        let references: String = (0..60)
            .map(|n| {
                format!("<LineRef ref='{}' version='1'/>\n<Line id='{}' version='1'/>", n * index, n + index)
            })
            .collect();
        folder.write(&format!("{index}.xml"), document(&references.repeat(2)));
    }
    let run = |threads, examples| Check::new().threads(threads).examples(examples).run(&folder.0).unwrap();
    let expected = run(1, 7);
    assert!(expected.rules.len() >= 3, "{expected}");
    for threads in [2, 3, 8, 64] {
        assert_eq!(run(threads, 7), expected);
    }
    let all = run(4, 10_000);
    for (few, all) in expected.rules.iter().zip(&all.rules) {
        assert_eq!((few.count, few.occurrences), (all.count, all.occurrences));
        assert_eq!(all.findings.len() as u64, all.count);
        assert_eq!(few.findings[..], all.findings[..few.findings.len()], "the first of all");
    }
    let none = run(4, 0);
    assert!(none.rules.iter().all(|rule| rule.findings.is_empty() && rule.count > 0));
}

#[test]
fn a_report_does_not_depend_on_the_order_in_an_archive() {
    let members: Vec<(String, String)> = (0..30)
        .map(|n| {
            let content = format!(
                "<LineRef ref='{}' version='1'/><LineRef ref='x' version='1'/><Line id='{n}' version='1'/>",
                n * 2
            );
            (format!("{n}.xml"), document(&content))
        })
        .collect();
    let mut members: Vec<(&str, &String)> =
        members.iter().map(|(name, content)| (&**name, content)).collect();
    let forward = archive(&members);
    members.reverse();
    let folder = Folder::with(&[("forward.zip", forward), ("backward.zip", archive(&members))]);
    let run = |name, threads| Check::new().threads(threads).run(folder.0.join(name)).unwrap();
    let expected = run("forward.zip", 1);
    assert_eq!(expected.rules.len(), 2, "{expected}");
    for (name, threads) in [("forward.zip", 8), ("backward.zip", 1), ("backward.zip", 8)] {
        assert_eq!(run(name, threads), expected, "{name} {threads}");
    }
}

#[test]
fn a_check_can_be_watched_and_stopped() {
    let folder = Folder::with(&[("a.xml", document(&"<Line id='x'/>\n".repeat(400_000)))]);
    let mut calls = 0;
    let watched = Check::new().on_progress(|progress| {
        calls += 1;
        assert!(progress.documents <= progress.of && progress.of == 1);
        ControlFlow::Continue(())
    });
    watched.run(&folder.0).unwrap();
    assert!(calls > 0);
    let stopped = Check::new().on_progress(|_| ControlFlow::Break(())).run(&folder.0);
    assert!(matches!(stopped, Err(Error::Stopped)));
}
