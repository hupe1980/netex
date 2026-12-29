+++
title = "Performance"
description = "How long netex takes to check and read the national timetables of Germany, Switzerland and Luxembourg, and how to measure your own."
weight = 11

[extra]
group = "Reference"
seo_title = "NeTEx validation benchmark on national timetables"
+++

All results are from an Apple M4 Pro with 14 cores, using the zip archives as published. The machine was busy with
other work, so the times are upper bounds.

## Checking

| Delivery | XML | Documents | Time | Peak memory |
|---|---|---|---|---|
| [Luxembourg](https://data.public.lu/fr/datasets/horaires-et-arrets-des-transport-publics-netex/) | 0.8 GB | 723 | 0.3 s | 35 MB |
| [Switzerland](https://data.opentransportdata.swiss/dataset/timetablenetex_2027) | 18.8 GB | 283 | 7 s | 430 MB |
| [Germany](https://archiv.opendata-oepnv.de/DELFI/) | 77.3 GB | 28,705 | 23 s | 800 MB |

Each document is read once, as a stream. Of its objects, only hashes of a fixed size are kept, so memory depends on the number
of objects and not on the size of the XML. Documents with findings are read a second time to find the line numbers.

## Reading

These runs read every object of a delivery in Rust:

| Delivery | Time | Peak memory |
|---|---|---|
| Luxembourg | 0.7 s | 260 MB |
| Switzerland | 47 s | 1.1 GB |
| Germany, 15.7 million objects | 63 s | 1.4 GB |

Reading only the kinds you need is much faster. A `Calendar` of Germany takes 24 s and 1 GB; one of Switzerland takes 5 s and 80 MB.

## Measure your own

From a clone of the repository, with [`just`](https://just.systems/) installed:

```sh
just bench delivery.zip
```

This runs each check twice and reports the second run, so that the speed of your disk does not count.

More threads are faster but use more memory. Set their number with `--threads`.
