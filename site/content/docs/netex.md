+++
title = "What is NeTEx?"
description = "NeTEx is the European XML standard for exchanging public transport stops, lines, timetables and fares. This page explains its parts, its data model and its pitfalls."
weight = 2

[extra]
group = "Start here"
seo_title = "What is NeTEx? The format explained with examples"
+++

NeTEx, short for Network Timetable Exchange, is the technical specification CEN/TS 16614. It is based on
[Transmodel](https://transmodel-cen.eu/) (EN 12896), the European reference data model for public transport.
The [XML schema](https://github.com/TransmodelEcosystem/NeTEx) is public. The current version is 2.0.

NeTEx covers planned data. Live data, such as delays, uses the related standard SIRI.

## Parts

| Part | Content |
|---|---|
| 1 | Network: stops, lines, routes |
| 2 | Timetables: journeys, times, calendars |
| 3 | Fares |
| 4 | European Passenger Information Profile (EPIP) |
| 5 | Alternative modes, such as sharing and pooling |
| 6 | European Passenger Information Accessibility Profile (EPIAP) |

## Why it matters

[Delegated Regulation (EU) 2017/1926](https://eur-lex.europa.eu/eli/reg_del/2017/1926/2024-03-04), amended by 2024/490,
requires data holders to provide travel data through national access points. For transport other than road, Article 4 names
NeTEx as one of the accepted formats, next to the rail specifications of Regulation 454/2011 and others. Other formats are
allowed if they are demonstrably compatible with these.

## How a delivery is organised

The root element is `PublicationDelivery`. It contains frames, and frames contain objects:

| Frame | Typical content |
|---|---|
| `ResourceFrame` | Operators, authorities, vehicle types |
| `SiteFrame` | Stop places and quays |
| `ServiceFrame` | Lines, scheduled stop points, journey patterns |
| `ServiceCalendarFrame` | Day types and operating periods |
| `TimetableFrame` | Journeys and their times |
| `CompositeFrame` | Other frames and shared defaults, such as the time zone |

A national delivery can have thousands of documents, often one per line, plus shared ones for stops and calendars.

## How the objects fit together

A journey does not contain its stops or dates. It refers to them, usually through several steps:

```text
ServiceJourney
├─ ServiceJourneyPattern ─ Line ─ Operator
│  └─ StopPointInJourneyPattern ─ ScheduledStopPoint
│                                 └─ PassengerStopAssignment ─ StopPlace, Quay
├─ TimetabledPassingTime  (arrival and departure at each stop of the pattern)
└─ DayType
   └─ DayTypeAssignment ─ date or OperatingPeriod
```

- **`ScheduledStopPoint`** is a stop as the timetable sees it. **`StopPlace`** and **`Quay`** are the physical station and
  platform. A `PassengerStopAssignment` links them, so a platform can change without touching the timetable.
- **`ServiceJourneyPattern`** is a sequence of stops. All journeys that serve the same stops share it.
- **`DayType`** is a type of day, such as "school days". Assignments define its actual dates.

One broken link makes a journey unusable. This is why most problems in real deliveries are about references.

## References and versions

An object has an identifier and usually a version:

```xml
<Operator id="ex:Operator:1" version="3">
  <Name>City Transport</Name>
</Operator>
```

There are two ways to refer to it:

| Reference | Meaning |
|---|---|
| `<OperatorRef ref="ex:Operator:1" version="3"/>` | The object is in the same document. Schema validators enforce this. |
| `<OperatorRef ref="ex:Operator:1" versionRef="3"/>` | The object is defined elsewhere, in another document or another source. |

Using `version` for an object in another document is a frequent mistake. See [`ref-outside`](@/docs/rules.md#ref-outside).

## Times and days

- **After midnight**, the clock starts again at `00:00:00`, and `ArrivalDayOffset` or `DepartureDayOffset` states the day. A
  missing offset sends the journey back in time. See [`time-backwards`](@/docs/rules.md#time-backwards).
- **Operating days** are often a string of bits in a `UicOperatingPeriod`. `ValidDayBits` of `1111100` for a week starting on
  Monday means Monday to Friday. A missing bit counts as active. See [`days-length`](@/docs/rules.md#days-length).

## Profiles

NeTEx is broad and often allows several ways to express the same fact. A profile chooses one and defines what must be present. EPIP
is the European profile for passenger information. Countries have their own, such as the Nordic and French profiles, or VDV 462
in Germany. A document that is valid in one profile may lack mandatory data in another.

## NeTEx and GTFS

[GTFS Schedule](https://gtfs.org/documentation/overview/) is a set of text files in a zip archive, designed for journey
planners. NeTEx has a wider scope and also covers how the data is planned and managed. The concepts correspond roughly like
this:

| GTFS | NeTEx |
|---|---|
| `agency.txt` | `Operator`, `Authority` |
| `routes.txt` | `Line` |
| `stops.txt` | `ScheduledStopPoint`, `StopPlace`, `Quay` |
| `trips.txt` | `ServiceJourney` |
| `stop_times.txt` | `TimetabledPassingTime` or `Call`, `StopPointInJourneyPattern` |
| `calendar.txt`, `calendar_dates.txt` | `DayType`, `DayTypeAssignment`, `OperatingPeriod` |

`netex` does not convert between them, but [reading](@/docs/reading.md) gives you the NeTEx side as typed objects.

## A small example

This complete document describes one line and its operator:

```xml
<?xml version="1.0" encoding="UTF-8"?>
<PublicationDelivery xmlns="http://www.netex.org.uk/netex" version="2.0">
  <PublicationTimestamp>2027-01-04T08:00:00Z</PublicationTimestamp>
  <ParticipantRef>ex</ParticipantRef>
  <dataObjects>
    <ResourceFrame id="ex:ResourceFrame:1" version="1">
      <organisations>
        <Operator id="ex:Operator:1" version="1">
          <Name>City Transport</Name>
        </Operator>
      </organisations>
    </ResourceFrame>
    <ServiceFrame id="ex:ServiceFrame:1" version="1">
      <lines>
        <Line id="ex:Line:1" version="1">
          <Name>Harbour to Airport</Name>
          <TransportMode>bus</TransportMode>
          <PublicCode>10</PublicCode>
          <OperatorRef ref="ex:Operator:1" version="1"/>
        </Line>
      </lines>
    </ServiceFrame>
  </dataObjects>
</PublicationDelivery>
```

Save it as `line.xml` and run `netex check line.xml`. Then change the `ref` and run it again to see your first finding.
