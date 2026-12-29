+++
title = "Rust"
description = "Check NeTEx deliveries from Rust with the netex crate: settings, report, progress and cancellation."
weight = 9

[extra]
group = "Libraries"
seo_title = "NeTEx Rust crate"
+++

```sh
cargo add netex
```

The crate needs Rust 1.89 or later and has two dependencies, `quick-xml` and `zip`. The command is behind the feature `cli`. The full
API is on [docs.rs](https://docs.rs/netex).

This page covers checking. To get data out of a delivery, see [Reading deliveries](@/docs/reading.md).

## Check a delivery

`netex::check(path)` uses the default settings. `Check` lets you change them:

```rust
use netex::{Check, Rule};

let report = Check::new()
    .allow(Rule::IdDuplicate)
    .allow_up_to(Rule::RefMissing, 120)
    .deny(Rule::RefOutside)
    .examples(20)
    .run("delivery.zip")?;

for rule in &report.rules {
    for finding in &rule.findings {
        println!("{}:{} {}: {}", finding.place.document, finding.place.line, rule.rule, finding.message);
    }
}
```

`Report` implements `Display` for the text report and has `to_json()` for the [JSON report](@/docs/command-line.md#json-report).
Problems inside the delivery are in the report. An `Error` means that there is no verdict.

## Show progress or stop early

`Check::on_progress` calls a function about ten times a second. Return `Break` to stop the check, for example after a time limit:

```rust
use std::{ops::ControlFlow, time::{Duration, Instant}};

let end = Instant::now() + Duration::from_secs(60);
let report = netex::Check::new()
    .on_progress(|progress| {
        eprintln!("{} of {} documents", progress.documents, progress.of);
        if Instant::now() < end { ControlFlow::Continue(()) } else { ControlFlow::Break(()) }
    })
    .run("delivery.zip")?;
```
