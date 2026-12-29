# Changelog

## 0.1.0 (2026-12-29)

First release.

- Check a document, a folder or a zip archive with 14 rules for references, identifiers, values, calendars, times and
  positions. Every finding has a file, line, column and surrounding object.
- Accept the findings of a rule completely or up to a number, so that a pipeline fails only for new ones.
- Read lines, stops, journeys and times as typed objects, and every other element with its complete content.
- Find the days on which each journey runs, from day types, periods, conditions and dated journeys.
- Command `netex` with `check`, `rules` and `explain`, reports as text or JSON, and exit status 0, 1 or 2.
- Python package with wheels, for Python 3.11 or later.
- Rust crate, for Rust 1.89 or later.

## 0.0.1 (2026-12-29)

- Reserves the name on crates.io and PyPI. No functions.
