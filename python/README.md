# netex

Fast validator and parser for [NeTEx](https://hupe1980.github.io/netex/docs/netex/) (CEN/TS 16614), the European standard for
public transport timetables. It finds errors down to the line, and reads lines, stops and journeys as typed objects. Written in
Rust, without Python dependencies.

[Documentation](https://hupe1980.github.io/netex/) ·
[Rules](https://hupe1980.github.io/netex/docs/rules/) ·
[Changelog](https://github.com/hupe1980/netex/blob/main/CHANGELOG.md)

```sh
pip install netex
```

## Check a delivery

A delivery is an XML document, a folder or a zip archive.

```python
import netex

report = netex.check("delivery.zip")
if not report.accepted:
    for finding in report.findings:
        print(f"{finding.document}:{finding.line} {finding.rule}: {finding.message}")
```

`netex.RULES["ref-missing"].explanation` tells you why a rule matters and how to fix its findings.
[All parameters, results and exceptions](https://hupe1980.github.io/netex/docs/python/)

## Read a delivery

Objects are read one at a time, so the size of the delivery does not matter:

```python
for line in netex.read("delivery.zip", netex.Line):
    print(line.public_code, line.name)

for journey in netex.read("delivery.zip", netex.ServiceJourney):
    print(journey.id, [stop.departure for stop in journey.times])
```

`netex.Calendar` works out on which days a journey runs:

```python
calendar = netex.Calendar("delivery.zip")
for journey in netex.read("delivery.zip", netex.ServiceJourney):
    print(journey.id, calendar.dates(journey))
```

[All types, and how to combine them](https://hupe1980.github.io/netex/docs/reading/)

## Use the command

```sh
netex check delivery.zip
uvx netex check delivery.zip    # without installing, using uv
```

[Options, exit status and JSON report](https://hupe1980.github.io/netex/docs/command-line/)

## Compatibility

Python 3.11 or later. Wheels for Linux (glibc and musl), macOS and Windows, on x86-64 and ARM64. Fully typed. The interfaces can
still change before version 1.0.

Licensed under MIT or Apache-2.0, at your option. An independent project, not affiliated with CEN or the NeTEx maintainers.
