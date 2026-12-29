+++
title = "Limits and safety"
description = "How netex handles untrusted NeTEx files, which limits apply, and what the check does not cover."
weight = 10

[extra]
group = "Reference"
seo_title = "Security, limits and what is not checked"
+++

## What is not checked

- **The XML schema.** Use [`xmllint`](@/docs/schema.md).
- **Some details of XML**: namespace prefixes that are not declared, and unusual characters in the names of elements and
  attributes. `xmllint` finds these too.
- **The content of `Extensions`**, because the standard leaves it open. References to objects in it are resolved.
- **The requirements of a profile**, such as mandatory fields.
- **References to passing times, calls and notice assignments in other documents.** These objects make up most of a delivery, and
  remembering all of them would take gigabytes. Within a document they are checked. The report says how many references were
  left out.
- **Travel times between stops.** Some deliveries, such as those following VDV 462, give these instead of passing times. For
  them, `time-backwards`, `time-zone` and `too-fast` have nothing to check.
- **Speeds between stops without a known position.** [`too-fast`](@/docs/rules.md#too-fast) says where positions are looked for.

## Untrusted files

`netex` runs locally. It does not use the network, modify files or follow links inside a folder. It refuses document type
declarations, so XML entities cannot expand or read other files. The text report replaces control characters, so a
delivery cannot manipulate your terminal. The code contains no `unsafe` Rust, and the parsers are fuzzed.

In JSON and in objects you read, text is exactly what the delivery contains. Escape it before you show it on a web page.

A file crafted to do harm can still use several gigabytes of memory before it reaches a limit, and running time is not limited. If
your service accepts files from strangers, run the check in a container with a memory limit and stop it after a while:

```sh
timeout 600 netex check delivery.zip --threads 4
```

## Limits

They are far above what the largest national deliveries need. What could not be read is never accepted.

| Limit | Value | If exceeded |
|---|---|---|
| Size of a document | 4 GiB | Document is `unreadable` |
| Size of a tag or text | 16 MiB | Document is `unreadable` |
| Depth of nested elements | 256 | Document is `unreadable` |
| Attributes of a tag | 256 | Document is `unreadable` |
| Objects in a document | 20,000,000 | Document is `unreadable` |
| References in a document to objects that come later | 20,000,000 | Document is `unreadable` |
| Stops and distinct trips between them in a document | 20,000,000 | Document is `unreadable` |
| Files in a delivery | 1,000,000 | No verdict |
| Objects remembered across documents | 200,000,000 | No verdict |
| Distinct objects referenced across documents | 5,000,000 | No verdict |
| Stops, trips, and pairs of stops with journeys that are too fast, across documents | 10,000,000 each | No verdict |

Reading has the same limits for size, depth and files. In addition, one object can have up to 64 MiB of text and 4,000,000 elements,
attributes and texts. `dates` of a period lists up to 40,000 days. A `Calendar` knows the years 1900 to 2199 and holds up to 4 GiB.

To report a vulnerability, see the [security policy](https://github.com/hupe1980/netex/security/policy).
