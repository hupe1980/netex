+++
title = "Reading deliveries"
description = "Read lines, stops, journeys, times and operating days from NeTEx in Python or Rust, one object at a time."
weight = 7

[extra]
group = "Read"
seo_title = "Parse NeTEx in Python and Rust"
+++

`netex` reads a delivery as a stream of objects. It never holds a complete document in memory, so the size of the delivery does
not matter. The input is an XML document, a folder or a zip archive.

## Read one kind of object

```python
import netex

for line in netex.read("delivery.zip", netex.Line):
    print(line.public_code, line.name, line.transport_mode)
```

```rust
for line in netex::read::<netex::Line>("delivery.zip")? {
    let line = line?;
    println!("{:?} {:?} {:?}", line.public_code(), line.name(), line.transport_mode());
}
```

Objects are found at any depth, such as quays inside their stop places.

If a value is not in the delivery, you get `None`. If it is present but malformed, such as the time `25:10:00`, you get an error
that names the object: `ValueError` in Python, `Error::Invalid` in Rust.

## Typed objects

Every object has `id` and `version`. These kinds have more:

| Kind | Values |
|---|---|
| `Operator` | `name`, `short_name`, `public_code` |
| `Line` | `name`, `short_name`, `public_code`, `private_code`, `transport_mode`, `operators`, `authority` |
| `ScheduledStopPoint` | `name`, `public_code`, `location` |
| `StopPlace` | `name`, `public_code`, `parent`, `location`, `quays` |
| `Quay` | `name`, `public_code`, `location` |
| `PassengerStopAssignment` | `stop_point`, `stop_place`, `quay` |
| `DestinationDisplay` | `name`, `front_text` |
| `ServiceJourneyPattern` | `name`, `line`, `destination_display`, `stops` |
| `StopPointInJourneyPattern` | `stop_point`, `destination_display` |
| `ServiceJourney` | `name`, `private_code`, `transport_mode`, `line`, `pattern`, `operator`, `day_types`, `conditions`, `times` |
| `DayType` | `name`, `days_of_week` |
| `DayTypeAssignment` | `day_type`, `operating_period`, `date`, `is_available` |
| `OperatingPeriod`, including `UicOperatingPeriod` | `from_date`, `to_date`, `dates` |
| `AvailabilityCondition` | `from_date`, `to_date`, `dates`, `is_available` |

[What is NeTEx?](@/docs/netex.md#how-the-objects-fit-together) explains how these objects relate to each other.

## Times

```python
for journey in netex.read("delivery.zip", netex.ServiceJourney):
    for stop in journey.times:
        print(stop.point or stop.stop_point, stop.arrival, stop.departure)
```

- **Times** count from the start of the first day of the journey and include day offsets. Python gives a `timedelta`, Rust a `Time`
  that prints as `25:10:00`. They are local times. The time zone is a default of the [frame](#all-other-elements).
- **Stops** are identified in one of two ways. Passing times have `point`, a `StopPointInJourneyPattern`. Calls have
  `stop_point`, a `ScheduledStopPoint`.

In Python, midnight is `timedelta(0)`, which counts as false. Test for a missing time with `stop.departure is None`.

## Operating days

Which days a journey runs on is spread over day types, assignments, periods and conditions. `Calendar` puts them together:

```python
from datetime import date

calendar = netex.Calendar("delivery.zip")
for journey in netex.read("delivery.zip", netex.ServiceJourney):
    if calendar.runs(journey, date(2027, 1, 11)):
        print(journey.id)
```

```rust
let calendar = netex::Calendar::read("delivery.zip")?;
let day = "2027-01-11".parse()?;
for journey in netex::read::<netex::ServiceJourney>("delivery.zip")? {
    let journey = journey?;
    if calendar.runs(&journey, day)? {
        println!("{:?}", journey.id());
    }
}
```

`calendar.dates(journey)` lists all days. A calendar is read in a pass of its own and stays in memory, for Germany in about 1 GB.

The standard leaves some combinations open. `Calendar` applies what published deliveries mean:

| In the delivery | Days |
|---|---|
| Several day types | The days of all of them |
| Assignments with `isAvailable` `false` | Removed last, unless `order` says otherwise |
| Period without day bits, day type with `DaysOfWeek` | Only these days of the week |
| `DaysOfWeek`, and assignments that only add or remove other days | These days of the week within the validity of the day type, with the exceptions |
| Day types and availability conditions | Days that both have |
| Only conditions with `IsAvailable` `false` | None |
| `DatedServiceJourney` with a reference to the journey | Its operating day is added, unless it is cancelled or replaced |

If the days are not in the delivery or depend on something else, such as holidays, you get an error with the reason: `ValueError`
in Python, `Error::NoDays` in Rust. The validity of lines and frames is not applied.

## Follow references

Other references are plain identifiers. `netex` does not resolve them, because that would mean keeping the whole delivery in
memory. Read the objects you need first, and keep only those. This example prints the operator of each line:

```python
operators = {operator.id: operator.name for operator in netex.read("delivery.zip", netex.Operator)}
for line in netex.read("delivery.zip", netex.Line):
    print(line.public_code, [operators.get(id) for id in line.operators])
```

## All other elements

NeTEx has hundreds of element types. Those without a type of their own are available as `Element`, by name:

```python
for notice in netex.read("delivery.zip", "Notice"):
    print(notice.id, notice.value("Text"))
```

Typed objects are elements too, so nothing in the delivery is out of reach:

```python
for line in netex.read("delivery.zip", netex.Line):
    print(line.value("Presentation/Colour"), line.attributes)
```

| Member | Gives |
|---|---|
| `tag`, `id`, `version`, `text`, `attributes`, `children` | Name and content of the element |
| `value(path)` | Text at a path such as `Centroid/Location/Latitude` |
| `reference(path)`, `references(path)` | The `ref` of the first element at a path, or of all |
| `child(path)`, `all(path)` | The first element at a path, or all |
| `document` | The document it comes from |
| `frame` | The surrounding frame and its defaults, such as `FrameDefaults/DefaultLocale/TimeZone` |

`str(element)` in Python and `to_string()` in Rust give the element as XML. Only comments, processing instructions and white
space between elements are lost.

To read several kinds in one pass, give Python a list, or use `Read::only` in Rust. Without any kind, you get every object in
the lists of a frame, and each frame after its objects.

## Order, errors and memory

- **Order:** documents are sorted by name, and objects keep their order in the document, regardless of the number of threads.
- **Errors:** if a document cannot be read to the end, you get its earlier objects and then `UnreadableError` in Python or
  `Error::Unreadable` in Rust, with the document and line. You can continue with the next document.
- **Memory:** threads read ahead, but hold no more than 16 MB of objects each. The process may use several times that amount,
  because the system keeps freed memory. Lower `threads` to use less.

Reading does not check the data. [Check](@/docs/getting-started.md) deliveries from others first.
