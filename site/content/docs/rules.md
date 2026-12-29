+++
title = "Rules"
description = "The 14 rules of netex: what each one finds, why it matters, how to fix it, and what it is based on."
weight = 3

[extra]
group = "Check"
seo_title = "NeTEx validation rules and how to fix errors"
+++

| Rule | Severity | Finds |
|---|---|---|
| [`unreadable`](#unreadable) | error | A document could not be read to the end |
| [`ref-missing`](#ref-missing) | error | A reference points to an object that is not in the delivery |
| [`ref-version`](#ref-version) | error | A reference points to a version that is not in the delivery |
| [`ref-outside`](#ref-outside) | warning | A reference with `version` points to another document |
| [`ref-external`](#ref-external) | note | An external reference points to an object outside the delivery |
| [`id-duplicate`](#id-duplicate) | error | An object is defined twice in one document |
| [`value-invalid`](#value-invalid) | error | A date, time or number cannot be read |
| [`days-length`](#days-length) | warning | The number of day bits does not match the period |
| [`days-none`](#days-none) | warning | The day bits contain no active day |
| [`dates-reversed`](#dates-reversed) | error | A period ends before it begins |
| [`time-backwards`](#time-backwards) | error | A journey goes back in time |
| [`time-zone`](#time-zone) | warning | A journey goes back by up to an hour between two stops |
| [`too-fast`](#too-fast) | warning | A journey is faster than any vehicle |
| [`location-invalid`](#location-invalid) | error | A position is incomplete, outside the valid range, or at 0, 0 |

You can read the same explanations in the terminal with `netex explain RULE`. To accept a rule or turn it into an error, use
[`--allow` and `--deny`](@/docs/command-line.md#options).

## Versions and profiles

The rules apply to NeTEx 1.x and 2.0 and to every profile, including EPIP, VDV 462 and the Nordic, French and Swiss profiles.
They rely only on what all profiles share. Requirements that only one profile has, such as its mandatory fields, are not checked.

For **VDV 462**, use `--deny ref-external`. Section 6.1 of that profile requires `version` on every reference.

## unreadable

**A document could not be read to the end.** By default: error.

Nothing after this place was checked. Objects defined there are unknown, so other documents may appear to have missing references. Fix this first, then check again.

A document must be well-formed XML in UTF-8 with the root element PublicationDelivery. Document type declarations are refused: NeTEx does not use them, and they are a common way to attack XML parsers. The limits on size and depth are far above what real deliveries need.

This rule cannot be allowed: a delivery that was not read completely cannot be accepted.

*Source: XML 1.0; NeTEx schema, NeTEx_publication.xsd, element PublicationDelivery*

## ref-missing

**A reference points to an object that is not in the delivery.** By default: error.

Anyone who imports the delivery finds a gap here: a journey without its stop, or a line without its operator.

Fix: add the object or correct the identifier. If the object is deliberately kept outside the delivery, use `versionRef` instead of `version`.

*Source: NeTEx schema, NeTEx_publication.xsd: key references over `ref` and `version`; netex_relationship_support.xsd: `versionRef` is for external references*

## ref-version

**A reference points to a version that is not in the delivery.** By default: error.

The object exists, but only in other versions. A strict importer finds nothing, and a lenient one may use outdated data.

Fix: refer to the version that is delivered. The usual cause is an object that got a new version while its references kept the old one.

*Source: NeTEx schema, NeTEx_publication.xsd: key references over `ref` and `version`*

## ref-outside

**A reference with `version` points to another document.** By default: warning.

The object exists, so no data is missing. But `version` promises that the object is in the same document, and a schema validator rejects the document because of it.

Fix: use `versionRef` instead of `version` for objects in other documents.

*Source: NeTEx schema, NeTEx_publication.xsd: key references apply within one document; netex_relationship_support.xsd: `versionRef` is for external references*

## ref-external

**An external reference points to an object outside the delivery.** By default: note.

This is allowed. A reference without `version` may point elsewhere, such as to a national stop register or to the other journey of a connection. Anyone who imports the delivery needs that other source too.

Check whether the listed objects should have been part of the delivery. For VDV 462, turn this into an error with `--deny ref-external`: that profile requires `version` on every reference.

*Source: NeTEx schema, netex_relationship_support.xsd: `versionRef` is for external references; VDV 462 (05/2020), 6.1*

## id-duplicate

**An object is defined twice in one document.** By default: error.

Two objects of the same kind share an identifier and a version, and also `order` if they have one. An importer keeps one of them, and nothing says which.

Fix: remove one if they are identical. Otherwise give each its own identifier or version.

*Source: NeTEx schema, NeTEx_publication.xsd: unique constraints over `id` and `version` per kind of object, up to NeTEx 1.3 also over `order`*

## value-invalid

**A date, time or number cannot be read.** By default: error.

The value is not written as the standard demands, so an importer rejects it or guesses. Checked are FromDate, ToDate, ValidDayBits, the times and day offsets of stops, Longitude and Latitude.

Fix: write dates as 2027-01-31, times as 08:30:00, and decimals with a point. Hours end at 24:00:00; ten past one on the next day is 01:10:00 with a day offset of 1, not 25:10:00.

*Source: NeTEx schema: xsd:date, xsd:dateTime, xsd:time, DayOffsetType, LongitudeType, LatitudeType*

## days-length

**The number of day bits does not match the period.** By default: warning.

ValidDayBits holds one bit for each day from FromDate to ToDate, both included. The standard treats a day without a bit as active, so with too few bits, journeys run on days nobody planned. Bits beyond the period have no effect.

Fix: write exactly one bit per day. If you are off by one, ToDate was probably meant to be excluded.

*Source: NeTEx schema, netex_serviceCalendar_version.xsd and netex_availabilityCondition_version.xsd: ValidDayBits, ToDate*

## days-none

**The day bits contain no active day.** By default: warning.

Every bit is 0, so journeys that depend on this period never run.

Fix: correct the bits, or remove the period and the journeys that use it.

*Source: NeTEx schema, netex_serviceCalendar_version.xsd: ValidDayBits*

## dates-reversed

**A period ends before it begins.** By default: error.

The period contains no day at all, so whatever depends on it is never valid.

Fix: swap or correct FromDate and ToDate.

*Source: NeTEx schema, netex_serviceCalendar_version.xsd: FromDate is the start, ToDate the end, included*

## time-backwards

**A journey goes back in time.** By default: error.

The vehicle would leave a stop before arriving there, or reach the next stop more than an hour before leaving the last one. Journey planners drop such journeys or show nonsense.

Fix: after midnight, set ArrivalDayOffset and DepartureDayOffset (DayOffset in calls). Without them, a time belongs to the first day. Otherwise correct the times. Only the first problem in each journey is shown.

*Source: NeTEx schema, netex_passingTimes_version.xsd: ArrivalDayOffset, DepartureDayOffset, by default 0*

## time-zone

**A journey goes back by up to an hour between two stops.** By default: warning.

This is correct when a journey crosses into another time zone and the times are local: a train leaves Lille at 13:28 and stops in Ashford at 13:15. Everywhere else, one of the times is wrong.

Fix: correct the times of journeys that stay in one time zone. If none of yours crosses a border between zones, turn this into an error with `--deny time-zone`.

*Source: NeTEx schema, netex_versionFrame_version.xsd: DefaultLocale gives the time zone where an element gives none*

## too-fast

**A journey is faster than any vehicle.** By default: warning.

Between two stops, the journey would have to go faster than 400 km/h in a straight line, or 1,200 km/h if the document has air transport. Usually one of the two positions is wrong: swapped digits, a placeholder, or a stop of the same name elsewhere. Passengers are then sent to the wrong place. Otherwise the times are wrong.

Fix: look at both stops on a map and correct the one that is off. A stop that appears in several findings is probably the wrong one.

The check allows a minute for rounded times, ten minutes if both times are the same, as services on demand have them, and an hour for each time zone to the west. It needs the positions of both stops, from ScheduledStopPoint or from the assigned StopPlace or Quay, in the same document or in one without journeys. If a stop has several positions, the nearest counts.

*Source: From experience; the NeTEx schema gives Location its meaning in netex_location_types.xsd*

## location-invalid

**A position is incomplete, outside the valid range, or at 0, 0.** By default: error.

Latitude runs from -90 to 90 and longitude from -180 to 180. The position 0, 0 is in the sea off West Africa and almost always means that no position was set.

Fix: correct the position, or leave out Location if it is unknown.

*Source: NeTEx schema, netex_location_types.xsd: LatitudeType, LongitudeType; 0, 0 from experience*
