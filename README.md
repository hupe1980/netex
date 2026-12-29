# netex

NeTEx (CEN/TS 16614) for Rust and Python.

> Experimental: pre-1.0, the API can change.

NeTEx is the European standard (CEN/TS 16614) for exchanging public transport networks, stops
and timetables as XML. Operators and authorities publish their schedules with it at the
national access points of the EU.

The goal:

- Read and write NeTEx files as typed values, also files larger than memory.
- Check a delivery: references that lead nowhere, versions that disagree, days without service.
- The European Passenger Information Profile (EPIP) as rules that name the element at fault.

This release reserves the name; it holds none of this yet.

An independent project, not affiliated with CEN or the NeTEx maintainers.

Dual-licensed under MIT or Apache-2.0.
