//! Reading: what is given, in which order, with which values, and that nothing is lost.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::time::{Duration, Instant};

use common::{Folder, archive, data, document};
use netex::{
    AvailabilityCondition, DayTypeAssignment, Element, Error, Kind, Line, OperatingPeriod, Quay, Read,
    ScheduledStopPoint, ServiceJourney, StopPlace,
};

fn folder(documents: &[&str]) -> Folder {
    let folder = Folder::new();
    for (index, content) in documents.iter().enumerate() {
        folder.write(&format!("{index}.xml"), document(content));
    }
    folder
}

fn all<K: Kind>(content: &str) -> Vec<K> {
    netex::read(&folder(&[content]).0).unwrap().collect::<Result<_, _>>().unwrap()
}

fn one<K: Kind>(content: &str) -> K {
    let mut found = all(content);
    assert_eq!(found.len(), 1);
    found.pop().unwrap()
}

fn names(elements: &[Element]) -> Vec<&str> {
    elements.iter().map(Element::tag).collect()
}

const FRAMES: &str = "<PublicationTimestamp>2026-12-29T00:00:00</PublicationTimestamp><dataObjects>\
    <CompositeFrame id='c' version='1'><ValidBetween id='v'><FromDate>2027-01-01</FromDate></ValidBetween>\
    <codespaces><Codespace id='x'/></codespaces>\
    <FrameDefaults><DefaultLocale><TimeZone>Europe/Berlin</TimeZone></DefaultLocale></FrameDefaults><frames>\
    <ServiceFrame id='s'><Network id='n'><Name>N</Name></Network><lines><Line id='1'/><Line id='2'/></lines>\
    </ServiceFrame><ServiceCalendarFrame id='k'><ServiceCalendar id='sc'><FromDate>2027-01-01</FromDate>\
    <dayTypes><DayType id='d'/></dayTypes></ServiceCalendar></ServiceCalendarFrame>\
    <SiteFrame id='e'/></frames></CompositeFrame><Loose id='l'/></dataObjects>";

#[test]
fn a_document_gives_its_objects_and_then_the_frames() {
    let elements: Vec<Element> = all(FRAMES);
    let expected = [
        "Codespace",
        "Network",
        "Line",
        "Line",
        "ServiceFrame",
        "DayType",
        "ServiceCalendar",
        "ServiceCalendarFrame",
        "SiteFrame",
        "CompositeFrame",
        "Loose",
        "PublicationDelivery",
    ];
    assert_eq!(names(&elements), expected);
}

#[test]
fn an_object_knows_its_frame() {
    let line = all::<Line>(FRAMES).remove(0);
    assert_eq!((line.id(), line.version(), line.document()), (Some("1"), None, "0.xml"));
    let frame = line.frame().unwrap();
    assert_eq!((frame.tag(), frame.id()), ("ServiceFrame", Some("s")));
    let composite = frame.frame().unwrap();
    assert_eq!(composite.value("FrameDefaults/DefaultLocale/TimeZone"), Some("Europe/Berlin"));
    assert_eq!(composite.value("ValidBetween/FromDate"), Some("2027-01-01"));
    let delivery = composite.frame().unwrap();
    assert_eq!(delivery.value("PublicationTimestamp"), Some("2026-12-29T00:00:00"));
    assert!(delivery.frame().is_none());
}

#[test]
fn a_kind_is_found_wherever_it_stands() {
    let places = "<SiteFrame id='f'><stopPlaces><StopPlace id='p'><quays><Quay id='a'/><Quay id='b'>\
        <Name>B</Name></Quay></quays></StopPlace></stopPlaces></SiteFrame>";
    assert_eq!(all::<Quay>(places)[1].name(), Some("B"));
    assert_eq!(all::<Quay>(places)[1].frame().unwrap().id(), Some("f"));
    assert_eq!(one::<StopPlace>(places).quays().len(), 2);
    let read = |names: &[&str]| -> Vec<Element> {
        let folder = folder(&[FRAMES]);
        Read::new().only(names.iter().copied()).open(&folder.0).unwrap().map(Result::unwrap).collect()
    };
    assert_eq!(
        names(&read(&["ValidBetween", "CompositeFrame", "TimeZone"])),
        ["ValidBetween", "CompositeFrame"]
    );
    assert!(read(&["Nothing"]).is_empty());
    assert!(read(&[]).is_empty());
}

#[test]
fn documents_come_by_name_whatever_the_threads() {
    let documents: Vec<String> = (0..60)
        .map(|index| {
            let lines: String =
                (0..index * 7 % 50).map(|line| format!("<Line id='{index}:{line}'/>")).collect();
            format!("<ServiceFrame><lines>{lines}</lines></ServiceFrame>")
        })
        .collect();
    let documents: Vec<(String, String)> =
        documents.iter().enumerate().rev().map(|(i, d)| (format!("{i:02}.xml"), document(d))).collect();
    let files: Vec<(&str, &str)> = documents.iter().map(|(n, d)| (n.as_str(), d.as_str())).collect();
    let folder = Folder::new();
    let path = folder.write("d.zip", archive(&files));
    let read = |threads| -> Vec<String> {
        Read::new().threads(threads).open(&path).unwrap().map(|e| e.unwrap().to_string()).collect()
    };
    let expected = read(1);
    assert_eq!(
        expected.iter().filter(|e| e.starts_with("<Line")).count(),
        (0..60).map(|i| i * 7 % 50).sum::<usize>()
    );
    assert!(expected[0].starts_with("<ServiceFrame"), "the document 00.xml holds no line");
    assert_eq!(expected, read(8));
}

#[test]
fn a_broken_document_is_an_error_between_the_others() {
    let folder = folder(&[
        "<ServiceFrame><lines><Line id='1'/></lines></ServiceFrame>",
        "<ServiceFrame><lines><Line id='2'/></lines></ServiceFrame>",
        "<ServiceFrame><lines><Line id='3'/></lines></ServiceFrame>",
    ]);
    let whole = document("<ServiceFrame>\n<lines><Line id='2'/>\n <Line id='x'/></lines></ServiceFrame>");
    folder.write("1.xml", &whole[..whole.find("x'/>").unwrap()]);
    let mut lines = netex::read::<Line>(&folder.0).unwrap();
    let mut id = || lines.next().unwrap().map(|line| line.id().unwrap().to_owned());
    assert_eq!((id().unwrap(), id().unwrap()), ("1".into(), "2".into()));
    let error = id().unwrap_err();
    assert!(
        matches!(&error, Error::Unreadable { document, line, .. } if document == "1.xml" && *line > 1),
        "{error}"
    );
    assert!(error.to_string().starts_with("1.xml:"), "{error}");
    assert_eq!(id().unwrap(), "3");
    assert!(lines.next().is_none());
    assert!(lines.next().is_none());
}

#[test]
fn a_reader_that_is_dropped_ends_at_once() {
    let lines = "<Line id='1'><Name>a name of some length</Name></Line>".repeat(20_000);
    let content = format!("<ServiceFrame><lines>{lines}</lines></ServiceFrame>");
    let folder = folder(&[content.as_str(); 20]);
    let mut reader = netex::read::<Line>(&folder.0).unwrap();
    assert!(reader.next().unwrap().is_ok());
    std::thread::sleep(Duration::from_millis(50));
    let start = Instant::now();
    drop(reader);
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[test]
fn an_element_written_out_reads_as_the_same() {
    let content = "<ServiceFrame><notices><Notice id='&lt;&quot;&#10;&amp;' xml:lang='de'><Text>a<!-- x --> &lt;b&gt; \
        <![CDATA[<c>&]]]]>&gt;</Text><Blank> </Blank><Empty/><gml:pos xmlns:gml='g'>1 2</gml:pos>\n  <Mixed>x<i/> y </Mixed>\
        </Notice></notices></ServiceFrame>";
    let read = |content: &str| {
        let folder = folder(&[content]);
        Read::new().only(["Notice"]).open(&folder.0).unwrap().next().unwrap().unwrap()
    };
    let notice = read(content);
    assert_eq!(notice.id(), Some("<\"\n&"));
    assert_eq!(notice.value("Text"), Some("a <b> <c>&]]>"));
    assert_eq!(notice.value("pos"), Some("1 2"));
    assert_eq!(
        notice.children().map(|child| child.tag().to_owned()).collect::<Vec<_>>(),
        ["Text", "Blank", "Empty", "pos", "Mixed"]
    );
    let written = notice.to_string();
    assert!(
        written.contains("<Blank> </Blank><Empty/><gml:pos") && written.contains("<Mixed>x<i/> y </Mixed>"),
        "{written}"
    );
    assert_eq!(
        read(&format!("<ServiceFrame><notices>{written}</notices></ServiceFrame>")).to_string(),
        written
    );
}

#[test]
fn text_after_an_element_does_not_become_part_of_it() {
    let line: Line = one(
        "<ServiceFrame><lines><Line id='1'><Name>a</Name> b <ShortName> </ShortName></Line></lines></ServiceFrame>",
    );
    assert_eq!((line.name(), line.short_name(), line.text()), (Some("a"), None, "b"));
}

#[test]
fn line_breaks_are_those_that_xml_means() {
    let content = "<ServiceFrame><notices><Notice id='a\r\nb&#13;'><Text>1\r\n2\r3&#13;4</Text></Notice></notices></ServiceFrame>";
    let folder = folder(&[content]);
    let notice = Read::new().only(["Notice"]).open(&folder.0).unwrap().next().unwrap().unwrap();
    assert_eq!((notice.id(), notice.value("Text")), (Some("a b\r"), Some("1\n2\n3\r4")));
}

#[test]
fn times_are_alike_for_passing_times_and_calls() {
    let journey = |inside: &str| -> ServiceJourney {
        one(&format!(
            "<TimetableFrame><vehicleJourneys><ServiceJourney id='j'>{inside}</ServiceJourney></vehicleJourneys></TimetableFrame>"
        ))
    };
    let show = |journey: &ServiceJourney| -> Vec<String> {
        let show = |time: Option<netex::Time>| time.map_or("-".into(), |time| time.to_string());
        journey
            .times()
            .unwrap()
            .iter()
            .map(|stop| format!("{} {}", show(stop.arrival), show(stop.departure)))
            .collect()
    };
    let passing = journey(
        "<passingTimes><TimetabledPassingTime><StopPointInJourneyPatternRef ref='p1'/><DepartureTime>23:50:00</DepartureTime>\
         </TimetabledPassingTime><TimetabledPassingTime><ArrivalTime>01:10:00</ArrivalTime><ArrivalDayOffset>1</ArrivalDayOffset>\
         </TimetabledPassingTime></passingTimes>",
    );
    let calls = journey(
        "<calls><Call><ScheduledStopPointRef ref='s1'/><Departure><Time>23:50:00</Time></Departure></Call>\
         <Call><Arrival><Time>01:10:00</Time><DayOffset>1</DayOffset></Arrival></Call></calls>",
    );
    assert_eq!(show(&passing), ["- 23:50:00", "25:10:00 -"]);
    assert_eq!(show(&calls), show(&passing));
    assert_eq!(passing.times().unwrap()[0].point(), Some("p1"));
    assert_eq!(calls.times().unwrap()[0].stop_point(), Some("s1"));
    let before = journey(
        "<passingTimes><TimetabledPassingTime><DepartureTime>23:59:00</DepartureTime><DepartureDayOffset>-1</DepartureDayOffset>\
         </TimetabledPassingTime></passingTimes>",
    );
    assert_eq!(show(&before), ["- -00:01:00"]);
}

#[test]
fn a_wrong_value_is_an_error_when_asked_for() {
    let journey: ServiceJourney = one(
        "<TimetableFrame><vehicleJourneys><ServiceJourney id='j'><passingTimes><TimetabledPassingTime>\
        <ArrivalTime>25:99:00</ArrivalTime></TimetabledPassingTime></passingTimes></ServiceJourney></vehicleJourneys></TimetableFrame>",
    );
    assert_eq!(journey.times().unwrap_err().to_string(), "ServiceJourney j: \"25:99:00\" is not a time");
    let stop: ScheduledStopPoint = one(
        "<ServiceFrame><scheduledStopPoints><ScheduledStopPoint id='s'><Location><Longitude>8,1\
        </Longitude><Latitude>50</Latitude></Location></ScheduledStopPoint></scheduledStopPoints></ServiceFrame>",
    );
    assert!(stop.location().is_err());
}

fn period(from: &str, to: &str, bits: &str) -> OperatingPeriod {
    one(&format!(
        "<ServiceCalendarFrame><operatingPeriods><UicOperatingPeriod id='u'><FromDate>{from}</FromDate><ToDate>{to}</ToDate>\
        <ValidDayBits>{bits}</ValidDayBits></UicOperatingPeriod></operatingPeriods></ServiceCalendarFrame>"
    ))
}

#[test]
fn dates_follow_the_bits_and_the_bounds() {
    let dates = |from: &str, to: &str, bits: &str| -> Vec<String> {
        period(from, to, bits).dates().unwrap().iter().map(ToString::to_string).collect()
    };
    assert_eq!(dates("2027-02-27", "2027-03-02", "1010"), ["2027-02-27", "2027-03-01"]);
    assert_eq!(dates("2027-02-27", "2027-03-01", "01"), ["2027-02-28", "2027-03-01"]);
    assert_eq!(dates("2027-02-28", "2027-03-01", "").len(), 2);
    assert_eq!(dates("2027-02-28", "2027-02-27", "11").len(), 0);
    assert_eq!(dates("2027-01-01T23:00:00Z", "2027-01-02T23:00:00Z", "11"), ["2027-01-02", "2027-01-03"]);
    let error = period("0001-01-01", "9999-12-31", "").dates().unwrap_err();
    assert!(error.to_string().contains("40,000 days"), "{error}");
    assert!(period("2027-01-01", "2027-01-02", "1x").dates().is_err());
    assert!(period("2027-01-01", "tomorrow", "1").dates().is_err());
}

#[test]
fn a_day_type_can_be_taken_out() {
    let assignments: Vec<DayTypeAssignment> = all("<ServiceCalendarFrame><dayTypeAssignments>\
        <DayTypeAssignment id='1'><Date>2027-01-01</Date><DayTypeRef ref='d'/><isAvailable>false</isAvailable></DayTypeAssignment>\
        <DayTypeAssignment id='2'><OperatingPeriodRef ref='p'/></DayTypeAssignment></dayTypeAssignments></ServiceCalendarFrame>");
    assert_eq!(assignments[0].date().unwrap().unwrap().to_string(), "2027-01-01");
    assert_eq!((assignments[0].day_type(), assignments[0].is_available().unwrap()), (Some("d"), false));
    assert_eq!(
        (assignments[1].operating_period(), assignments[1].is_available().unwrap()),
        (Some("p"), true)
    );
    let condition: AvailabilityCondition = one(
        "<ServiceCalendarFrame><validityConditions><AvailabilityCondition id='a'>\
        <FromDate>2027-01-01</FromDate><ToDate>2027-01-03</ToDate></AvailabilityCondition></validityConditions></ServiceCalendarFrame>",
    );
    assert_eq!(condition.dates().unwrap().len(), 3);
}

#[test]
fn the_example_delivery_reads() {
    let good = data("good");
    let elements: Vec<Element> = netex::read(&good).unwrap().collect::<Result<_, _>>().unwrap();
    assert!(elements.iter().any(|element| element.tag() == "ServiceJourney"));
    assert_eq!(elements.last().unwrap().tag(), "PublicationDelivery");
    assert!(matches!(netex::read::<Line>(good.join("nothing")), Err(Error::Open { .. })));
}
