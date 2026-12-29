+++
title = "netex: fast NeTEx validator and parser for Python and Rust"
description = "Check and read NeTEx (CEN/TS 16614) timetables. netex finds errors down to the line, handles whole countries in seconds, and is free and open source."
template = "index.html"

[extra]
python = """
```python
import netex

calendar = netex.Calendar("delivery.zip")
for journey in netex.read("delivery.zip", netex.ServiceJourney):
    print(journey.id, calendar.dates(journey))
    for stop in journey.times:
        print(stop.arrival, stop.departure)
```
"""
rust = """
```rust
for line in netex::read::<netex::Line>("delivery.zip")? {
    let line = line?;
    println!("{:?} {:?}", line.public_code(), line.name());
}
```
"""

[[extra.speed]]
country = "Germany"
time = "23 s"
xml = "77.3 GB"
documents = "28,705"
memory = "800 MB"

[[extra.speed]]
country = "Switzerland"
time = "7 s"
xml = "18.8 GB"
documents = "283"
memory = "430 MB"

[[extra.speed]]
country = "Luxembourg"
time = "0.3 s"
xml = "0.8 GB"
documents = "723"
memory = "35 MB"

[[extra.lines]]
name = "References"
stops = [
  { rule = "ref-missing", text = "The object is not in the delivery" },
  { rule = "ref-version", text = "Only other versions of it are" },
  { rule = "ref-outside", text = "It is in another document" },
  { rule = "ref-external", text = "It is outside the delivery" },
]

[[extra.lines]]
name = "Values and calendars"
stops = [
  { rule = "value-invalid", text = "A date, time or number is malformed" },
  { rule = "days-length", text = "Day bits do not match the period" },
  { rule = "days-none", text = "No day is active" },
  { rule = "dates-reversed", text = "The period ends before it begins" },
]

[[extra.lines]]
name = "Times and places"
stops = [
  { rule = "time-backwards", text = "A journey goes back in time" },
  { rule = "time-zone", text = "It goes back by up to an hour" },
  { rule = "too-fast", text = "No vehicle could make it in time" },
  { rule = "location-invalid", text = "A position is out of range or at 0, 0" },
]

[[extra.lines]]
name = "Documents"
stops = [
  { rule = "unreadable", text = "Broken, truncated or not NeTEx" },
  { rule = "id-duplicate", text = "An object is defined twice" },
]

[[extra.questions]]
question = "What is NeTEx?"
answer = "NeTEx (Network Timetable Exchange, CEN/TS 16614) is the European standard for exchanging public transport stops, lines, timetables and fares as XML. EU law names it as a format for national access points. [NeTEx explained](@/docs/netex.md)"

[[extra.questions]]
question = "How do I validate a NeTEx file?"
answer = "Run `uvx netex check delivery.zip` for the content and `xmllint` for the XML schema. The schema covers structure; `netex` covers whether references, days, times and positions make sense. [Schema validation](@/docs/schema.md)"

[[extra.questions]]
question = "Which versions and profiles are supported?"
answer = "NeTEx 1.x and 2.0, with any profile, including EPIP, the Nordic and French profiles and VDV 462. Requirements that only one profile has, such as its mandatory fields, are not checked. [Versions and profiles](@/docs/rules.md#versions-and-profiles)"

[[extra.questions]]
question = "Does it convert NeTEx to GTFS?"
answer = "No. `netex` gives you the objects, and your code decides what to do with them. [How NeTEx relates to GTFS](@/docs/netex.md#netex-and-gtfs)"

[[extra.questions]]
question = "Does my data leave my machine?"
answer = "No. `netex` runs locally, never uses the network and does not modify your files. [Limits and safety](@/docs/limits.md)"

[[extra.questions]]
question = "Is it free for commercial use?"
answer = "Yes. It is open source under the MIT or Apache-2.0 licence, whichever you prefer."
+++
