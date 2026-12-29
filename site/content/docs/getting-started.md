+++
title = "Getting started"
description = "Install netex, check your first NeTEx delivery, and understand the report."
weight = 1

[extra]
group = "Start here"
seo_title = "Validate a NeTEx file: getting started"
+++

## Install

With [uv](https://docs.astral.sh/uv/) you can run `netex` without installing it:

```sh
uvx netex check delivery.zip
```

To install it, choose one of these:

```sh
pip install netex                    # command and Python package
cargo install netex --features cli   # command, built from source
```

The Python package has wheels for Linux, macOS and Windows and needs Python 3.11 or later.

## Check a delivery

A delivery is everything that belongs together: one XML document, a folder including subfolders, or a zip archive. You do
not need to unpack archives.

```sh
netex check delivery.zip
```

Always check the complete delivery. Objects are often defined in one document and used in another, so a single document may
seem to have missing references.

Files that do not end in `.xml` are skipped and listed in the report.

## Read the report

```text
error[ref-missing]: A reference points to an object that is not in the delivery
  line-12.xml:4182:9  in PassengerStopAssignment ex:PassengerStopAssignment:7
    <QuayRef ref="ex:Quay:4711" version="3"/>
    no object ex:Quay:4711, 313 times
  … 12 more, 1,204 references in all
```

From top to bottom, a finding shows:

1. The severity, the [rule](@/docs/rules.md) and what is wrong.
2. The document, line and column, and the object that contains the problem. Many editors and terminals open
   `line-12.xml:4182:9` directly.
3. The XML tag at that place.
4. The details. All references to the same missing object count as one finding, here with 313 occurrences.
5. How many findings of this rule are not shown. Use `--examples 100` to see more.

Fix `unreadable` documents first, because objects in them are unknown and may cause other findings.

To learn why a rule matters and how to fix its findings, run:

```sh
netex explain ref-missing
```

## Decide what counts

| Severity | Meaning |
|---|---|
| Error | Breaks the standard or makes the data unusable. The delivery is not accepted. |
| Warning | Breaks the standard but is still usable, or is probably wrong. |
| Note | Often correct, but worth knowing. |

You can change this for your delivery:

```sh
netex check delivery.zip --allow id-duplicate --deny ref-outside
```

`--allow` still reports a rule but accepts its findings. `--deny` turns a rule into an error.

## Next steps

- [Run the check in CI](@/docs/ci.md) before you publish.
- [Validate against the XML schema](@/docs/schema.md) as well.
- [Read lines, stops and journeys](@/docs/reading.md) in Python or Rust.
