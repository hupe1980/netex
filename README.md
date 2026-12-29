# netex

Fast validator and parser for [NeTEx](https://hupe1980.github.io/netex/docs/netex/) (CEN/TS 16614), the European standard for
public transport timetables. Available as a command, a Python package and a Rust crate.

[Documentation](https://hupe1980.github.io/netex/) ·
[Rules](https://hupe1980.github.io/netex/docs/rules/) ·
[Changelog](https://github.com/hupe1980/netex/blob/main/CHANGELOG.md)

```console
$ netex check delivery.zip
error[ref-missing]: A reference points to an object that is not in the delivery
  line-1.xml:10:11  in Line ex:Line:1
    <OperatorRef ref="ex:Operator:1" version="1"/>
    no object ex:Operator:1

error[time-backwards]: A journey goes back in time
  line-1.xml:59:13  in TimetabledPassingTime ex:TimetabledPassingTime:1:2
    <TimetabledPassingTime id="ex:TimetabledPassingTime:1:2" version="1">
    arrival 00:05:00 after 23:55:00

Not accepted: 2 errors
2 documents, 4 kB, 19 objects, 9 references
Why it matters and how to fix it: netex explain ref-missing
```

- **Precise:** every finding has a file, line and column. A thousand references to one missing stop are one finding.
- **Explained:** every rule says why it matters, how to fix it and what it is based on.
- **Fast:** all of Germany, 77 GB of XML, takes 23 seconds.
- **Safe:** no `unsafe` code, no network access, and limits for untrusted files.

> The interfaces can still change before version 1.0.

## Install

```sh
uvx netex check delivery.zip          # run without installing, using uv
pip install netex                     # command and Python package
cargo install netex --features cli    # command, built from source
cargo add netex                       # Rust library
```

## Check

A delivery is an XML document, a folder or a zip archive. The exit status is 0 if it is accepted, 1 if it is not, and 2 if there is
no verdict. `--format json` writes a report for
[other programs](https://hupe1980.github.io/netex/docs/command-line/#json-report).

| Rule | Finds | Severity |
|---|---|---|
| `unreadable` | Document that is truncated, malformed or not NeTEx | error |
| `ref-missing` | Reference to an object that is not in the delivery | error |
| `ref-version` | Reference to a version that is not in the delivery | error |
| `ref-outside` | Reference with `version` to an object in another document | warning |
| `ref-external` | External reference to an object outside the delivery | note |
| `id-duplicate` | Object defined twice in one document | error |
| `value-invalid` | Date, time or number that cannot be read | error |
| `days-length` | Day bits that do not match their period | warning |
| `days-none` | Day bits without an active day | warning |
| `dates-reversed` | Period that ends before it begins | error |
| `time-backwards` | Journey that goes back in time | error |
| `time-zone` | Journey that goes back by up to an hour between two stops | warning |
| `too-fast` | Journey faster than any vehicle, usually because a stop has a wrong position | warning |
| `location-invalid` | Position that is incomplete, out of range, or at 0, 0 | error |

`--allow RULE` accepts the findings of a rule, `--allow RULE=COUNT` only so many of them, and `--deny RULE` turns it into an error.

The rules apply to NeTEx 1.x and 2.0 and to all profiles, including EPIP and VDV 462. Requirements that only one profile has
are not checked. For the XML schema, use [`xmllint`](https://hupe1980.github.io/netex/docs/schema/).

From Python:

```python
import netex

report = netex.check("delivery.zip", allow=["id-duplicate"])
if not report.accepted:
    for finding in report.findings:
        print(f"{finding.document}:{finding.line} {finding.rule}: {finding.message}")
```

From Rust:

```rust,no_run
use netex::{Check, Rule};

let report = Check::new().allow(Rule::IdDuplicate).run("delivery.zip")?;
if !report.accepted {
    println!("{report}");
}
# Ok::<(), netex::Error>(())
```

## Read

Get lines, stops, journeys and times as typed objects, one at a time, from deliveries of any size. Every other NeTEx element is
available too. [More about reading](https://hupe1980.github.io/netex/docs/reading/)

```python
for line in netex.read("delivery.zip", netex.Line):
    print(line.public_code, line.name)

calendar = netex.Calendar("delivery.zip")    # the days on which journeys run
for journey in netex.read("delivery.zip", netex.ServiceJourney):
    print(journey.id, calendar.dates(journey))
```

```rust,no_run
for line in netex::read::<netex::Line>("delivery.zip")? {
    let line = line?;
    println!("{:?} {:?}", line.public_code(), line.name());
}
# Ok::<(), netex::Error>(())
```

## Performance

Checking published national timetables on an Apple M4 Pro with 14 cores:

| Delivery | XML | Documents | Time | Peak memory |
|---|---|---|---|---|
| Luxembourg | 0.8 GB | 723 | 0.3 s | 35 MB |
| Switzerland | 18.8 GB | 283 | 7 s | 430 MB |
| Germany | 77.3 GB | 28,705 | 23 s | 800 MB |

[Results for reading, and how to measure your own](https://hupe1980.github.io/netex/docs/performance/)

## Contributing

Please report wrong or missing findings as an [issue](https://github.com/hupe1980/netex/issues), if possible with a small example.
`just ci` runs all checks, and `just` lists the other tasks. Report vulnerabilities
[privately](https://github.com/hupe1980/netex/security/policy).

## License

[MIT](https://github.com/hupe1980/netex/blob/main/LICENSE-MIT) or
[Apache-2.0](https://github.com/hupe1980/netex/blob/main/LICENSE-APACHE), at your option. This is an independent project, not
affiliated with CEN or the NeTEx maintainers.
