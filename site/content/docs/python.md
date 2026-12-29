+++
title = "Python"
description = "Check NeTEx deliveries from Python: functions, report, rules and exceptions of the netex package."
weight = 8

[extra]
group = "Libraries"
seo_title = "NeTEx Python package"
+++

```sh
pip install netex
```

The package needs Python 3.11 or later and has no dependencies. There are wheels for Linux (glibc and musl), macOS and Windows,
on x86-64 and ARM64. It is fully typed.

This page covers checking. To get data out of a delivery, see [Reading deliveries](@/docs/reading.md).

## Check a delivery

```python
import netex

report = netex.check("delivery.zip")
if not report.accepted:
    for finding in report.findings:
        print(f"{finding.document}:{finding.line} {finding.rule}: {finding.message}")
```

`netex.check(path, *, allow=(), deny=(), examples=5, threads=0)`

| Parameter | Meaning |
|---|---|
| `path` | XML document, folder or zip archive, as `str` or `Path` |
| `allow` | Rules to report but accept, completely (`"id-duplicate"`) or up to a number of findings (`"ref-missing=120"`) |
| `deny` | Rules to treat as errors |
| `examples` | Findings to report per rule; all are counted |
| `threads` | Documents to read in parallel; 0 means one per core |

The check releases the GIL, so your other threads keep running. Ctrl-C stops it.

## Report

| Member of `Report` | Meaning |
|---|---|
| `accepted` | Whether the delivery has no errors, apart from allowed ones |
| `findings` | The findings of all rules in one list |
| `rules` | One `RuleReport` per rule with findings |
| `documents`, `bytes`, `objects`, `references` | What was read |
| `unchecked_references`, `left_out` | [What was not checked](@/docs/limits.md#what-is-not-checked) |
| `str(report)` | The report as text |
| `report.to_json()` | The report as [JSON](@/docs/command-line.md#json-report) |

A `Finding` has `rule`, `severity`, `allowed`, `message`, `occurrences`, `document`, `line`, `column`, `tag` and `object`.
A `RuleReport` has `rule`, `severity`, `allowed`, `allowed_up_to`, `title`, `count`, `occurrences`, `elements` and
`findings`.

`netex.RULES` maps the name of each rule to its `severity`, `title`, `explanation` and `source`.

## Exceptions

Problems inside the delivery are in the report. An exception means that there is no verdict:

| Exception | Cause |
|---|---|
| `OSError`, such as `FileNotFoundError` | The delivery cannot be opened |
| `netex.NetexError` | Damaged archive, nothing to check, or exceeded [limit](@/docs/limits.md) |
| `ValueError` | Unknown rule in `allow` or `deny` |
