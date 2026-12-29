//! The days of journeys, in every way deliveries state them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use common::{Folder, document};
use netex::{Calendar, Date, Error, ServiceJourney};

/// The days of January 2027 on which the first journey runs, or why they are not known.
fn days(documents: &[&str]) -> Result<Vec<u8>, String> {
    let folder = Folder::new();
    for (index, content) in documents.iter().enumerate() {
        folder.write(&format!("{index}.xml"), document(content));
    }
    let calendar = Calendar::read(&folder.0).unwrap();
    let journey = netex::read::<ServiceJourney>(&folder.0).unwrap().next().unwrap().unwrap();
    let mut days = Vec::new();
    for number in 1..=31 {
        match calendar.runs(&journey, Date::new(2027, 1, number).unwrap()) {
            Ok(true) => days.push(number),
            Ok(false) => {}
            Err(error @ Error::NoDays { .. }) => return Err(error.to_string()),
            Err(error) => panic!("{error}"),
        }
    }
    if let Ok(dates) = calendar.dates(&journey) {
        let january = dates.iter().filter(|date| (date.year(), date.month()) == (2027, 1));
        assert!(january.map(|date| date.day()).eq(days.iter().copied()));
    }
    Ok(days)
}

fn journey(content: &str) -> String {
    format!(
        "<TimetableFrame><vehicleJourneys><ServiceJourney id='j'>{content}</ServiceJourney></vehicleJourneys></TimetableFrame>"
    )
}

fn of_types(types: &[&str]) -> String {
    let references: String = types.iter().map(|id| format!("<DayTypeRef ref='{id}'/>")).collect();
    journey(&format!("<dayTypes>{references}</dayTypes>"))
}

fn calendar(content: &str) -> String {
    format!("<ServiceCalendarFrame><all>{content}</all></ServiceCalendarFrame>")
}

fn period(id: &str, from: u8, to: u8, bits: &str) -> String {
    let bits = if bits.is_empty() { String::new() } else { format!("<ValidDayBits>{bits}</ValidDayBits>") };
    format!(
        "<UicOperatingPeriod id='{id}'><FromDate>2027-01-{from:02}T00:00:00</FromDate>\
         <ToDate>2027-01-{to:02}T00:00:00</ToDate>{bits}</UicOperatingPeriod>"
    )
}

fn day_type(id: &str, week: &str) -> String {
    if week.is_empty() {
        return format!("<DayType id='{id}'/>");
    }
    format!(
        "<DayType id='{id}'><properties><PropertyOfDay><DaysOfWeek>{week}</DaysOfWeek></PropertyOfDay></properties>\
         </DayType>"
    )
}

/// `what` is a date or the identifier of a period.
fn assign(day_type: &str, what: &str, available: bool) -> String {
    let what = if what.starts_with("20") {
        format!("<Date>{what}</Date>")
    } else {
        format!("<OperatingPeriodRef ref='{what}'/>")
    };
    format!(
        "<DayTypeAssignment>{what}<DayTypeRef ref='{day_type}'/><isAvailable>{available}</isAvailable></DayTypeAssignment>"
    )
}

#[test]
fn day_types_have_the_days_of_their_assignments() {
    let content = day_type("a", "")
        + &day_type("b", "")
        + &period("p", 4, 10, "1100001")
        + &assign("a", "2027-01-05", false)
        + &assign("a", "p", true)
        + &assign("a", "2027-01-20", true)
        + &assign("b", "2027-01-31", true);
    assert_eq!(days(&[&calendar(&content), &of_types(&["a"])]).unwrap(), [4, 10, 20], "removed days last");
    assert_eq!(days(&[&calendar(&content), &of_types(&["a", "b"])]).unwrap(), [4, 10, 20, 31]);
    // What comes later in the order counts.
    let ordered = content.replacen("<DayTypeAssignment>", "<DayTypeAssignment order='1'>", 1).replacen(
        "<DayTypeAssignment><OperatingPeriodRef",
        "<DayTypeAssignment order='2'><OperatingPeriodRef",
        1,
    );
    assert_eq!(days(&[&calendar(&ordered), &of_types(&["a"])]).unwrap(), [4, 5, 10, 20]);
}

#[test]
fn days_of_the_week_restrict_a_period_without_bits() {
    let week = day_type("a", "Monday Weekend") + &assign("a", "p", true);
    let of = |period: String| days(&[&calendar(&(week.clone() + &period)), &of_types(&["a"])]).unwrap();
    assert_eq!(of(period("p", 4, 12, "")), [4, 9, 10, 11]);
    assert_eq!(of(period("p", 4, 6, "111")), [4, 5, 6], "bits are exact");
}

#[test]
fn days_of_the_week_have_exceptions_or_a_list() {
    let validity = "<ValidBetween><FromDate>2027-01-11</FromDate><ToDate>2027-01-24</ToDate></ValidBetween>";
    let mondays = day_type("a", "Monday").replace("<properties>", &format!("{validity}<properties>"));
    let of = |content: String| days(&[&calendar(&content), &of_types(&["a"])]).unwrap();
    assert_eq!(of(mondays.clone()), [11, 18]);
    let exceptions = assign("a", "2027-01-18", false) + &assign("a", "2027-01-13", true);
    assert_eq!(of(mondays.clone() + &exceptions), [11, 13]);
    // A Monday would not be listed if every Monday counted.
    assert_eq!(of(mondays + &assign("a", "2027-01-18", true)), [18]);
}

#[test]
fn conditions_restrict_day_types_or_stand_alone() {
    let condition = |id: &str, content: &str| {
        format!("<AvailabilityCondition id='{id}'>{content}</AvailabilityCondition>")
    };
    let from = |from: &str| format!("<FromDate>{from}T00:00:00</FromDate>");
    let content = condition("open", &from("2027-01-29"))
        + &condition("bits", &format!("{}<ValidDayBits>1010</ValidDayBits>", from("2027-01-26")))
        + &condition("not", &format!("{}<IsAvailable>false</IsAvailable>", from("2027-01-31")))
        + &condition("both", &format!("<WithConditionRef ref='bits'/>{}", from("2027-01-28")))
        + &day_type("a", "")
        + &period("p", 20, 31, "")
        + &assign("a", "p", true);
    let of = |conditions: &[&str], more: &str| {
        let list: String =
            conditions.iter().map(|id| format!("<AvailabilityConditionRef ref='{id}'/>")).collect();
        let journey = journey(&format!("<validityConditions>{list}</validityConditions>{more}"));
        days(&[&calendar(&content), &journey]).unwrap()
    };
    let day_types = "<dayTypes><DayTypeRef ref='a'/></dayTypes>";
    assert_eq!(of(&["open"], ""), [29, 30, 31]);
    assert_eq!(of(&["open"], day_types), [29, 30, 31]);
    assert_eq!(of(&["bits"], ""), [26, 28, 30, 31], "days without a bit are active");
    assert_eq!(of(&["both"], ""), [28, 30, 31]);
    assert_eq!(of(&["open", "not"], day_types), [29, 30]);
    assert_eq!(of(&["not"], day_types), [0; 0], "nothing says when it runs");
    let inline = "<ValidBetween><FromDate>2027-01-30</FromDate></ValidBetween>";
    assert_eq!(days(&[&calendar(&content), &journey(&(day_types.to_owned() + inline))]).unwrap(), [30, 31]);
}

#[test]
fn operating_days_date_periods_and_journeys() {
    let day = |number: u8| {
        format!(
            "<OperatingDay id='d{number}'><CalendarDate>2027-01-{number:02}</CalendarDate></OperatingDay>"
        )
    };
    let period = "<OperatingPeriod id='p'><FromOperatingDayRef ref='d4'/><ToOperatingDayRef ref='d6'/></OperatingPeriod>";
    let content =
        calendar(&(day(4) + &day(6) + &day(9) + period + &day_type("a", "") + &assign("a", "p", true)));
    assert_eq!(days(&[&content, &of_types(&["a"])]).unwrap(), [4, 5, 6]);
    let dated = |day: u8, more: &str| {
        format!(
            "<DatedServiceJourney id='{day}'>{more}<ServiceJourneyRef ref='j'/><OperatingDayRef ref='d{day}'/>\
             </DatedServiceJourney>"
        )
    };
    let dated = dated(9, "") + &dated(4, "<ServiceAlteration>cancellation</ServiceAlteration>");
    let journeys = journey("").replace("<ServiceJourney ", &format!("{dated}<ServiceJourney "));
    assert_eq!(days(&[&content, &journeys]).unwrap(), [9]);
    // A day that is missing concerns its journey, not the others.
    let unknown = journeys.replace("ref='d9'", "ref='d7'");
    assert!(days(&[&content, &unknown]).unwrap_err().ends_with("OperatingDay d7 is not in the delivery"));
    let other = unknown.replace("<ServiceJourneyRef ref='j'/>", "<ServiceJourneyRef ref='other'/>");
    let of_a = other.replace(
        "<ServiceJourney id='j'>",
        "<ServiceJourney id='j'><dayTypes><DayTypeRef ref='a'/></dayTypes>",
    );
    assert_eq!(days(&[&content, &of_a]).unwrap(), [4, 5, 6]);
}

#[test]
fn an_identifier_means_the_object_of_its_document_first() {
    let of = |day: &str| calendar(&(day_type("a", "") + &assign("a", day, true)));
    let own = of("2027-01-03") + &of_types(&["a"]);
    assert_eq!(days(&[&of("2027-01-02"), &own]).unwrap(), [3]);
    assert_eq!(days(&[&of("2027-01-02"), &of("2027-01-02"), &of_types(&["a"])]).unwrap(), [2]);
    let unclear = days(&[&of("2027-01-02"), &of("2027-01-03"), &of_types(&["a"])]).unwrap_err();
    assert_eq!(
        unclear,
        "the days of ServiceJourney j are not known: DayType a is defined several times with different days"
    );
}

#[test]
fn what_is_not_known_is_said() {
    let reason = |content: &str, journey: &str| {
        let error = days(&[&calendar(content), journey]).unwrap_err();
        error.strip_prefix("the days of ServiceJourney j are not known: ").unwrap().to_owned()
    };
    let a = of_types(&["a"]);
    assert_eq!(reason("", &journey("")), "it has neither day types nor availability conditions");
    assert_eq!(reason("", &a), "DayType a is not in the delivery");
    assert_eq!(reason(&day_type("a", ""), &a), "DayType a has no days assigned");
    let assigned = day_type("a", "") + &assign("a", "p", true);
    assert_eq!(reason(&assigned, &a), "the period p is not in the delivery");
    let broken = assigned + &period("p", 4, 32, "");
    assert_eq!(reason(&broken, &a), "UicOperatingPeriod p: \"2027-01-32T00:00:00\" is not a date");
    let holidays = "<DayType id='a'><properties><PropertyOfDay><HolidayTypes>NationalHoliday</HolidayTypes>\
                    </PropertyOfDay></properties></DayType>";
    assert_eq!(reason(holidays, &a), "DayType a depends on HolidayTypes");
    // Listed one by one, holidays are days like any other.
    let listed = holidays.to_owned() + &assign("a", "2027-01-01", true);
    assert_eq!(days(&[&calendar(&listed), &a]).unwrap(), [1]);
    let circle = "<AvailabilityCondition id='c'><WithConditionRef ref='c'/></AvailabilityCondition>";
    let of_circle = journey("<validityConditions><AvailabilityConditionRef ref='c'/></validityConditions>");
    assert_eq!(reason(circle, &of_circle), "AvailabilityCondition c depends on too many others");
}

#[test]
fn a_document_that_cannot_be_read_leaves_no_calendar() {
    let folder = Folder::with(&[("a.xml", document("<ServiceFrame>"))]);
    assert!(matches!(Calendar::read(&folder.0), Err(Error::Unreadable { .. })));
}
