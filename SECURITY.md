# Security policy

`netex` is made to read large files from untrusted sources. A crash, unbounded use of memory, or a wrong verdict caused by a crafted
file is a vulnerability.

## Report a vulnerability

Please use [GitHub security advisories](https://github.com/hupe1980/netex/security/advisories/new), not a public issue. Include the
file if you can.

## What to expect

- `netex` does not use the network, modify files or follow links inside a folder.
- Document type declarations are refused, so XML entities cannot expand or read other files.
- Size, depth and count are [limited](https://hupe1980.github.io/netex/docs/limits/). A delivery that could not be read completely is
  never accepted.
- The text report shows control characters, and characters that change the direction of text, as numbers.
- The crate contains no `unsafe` code. Its parsers are fuzzed.

## What you need to do

- Limit time and memory if you accept files from strangers. A crafted delivery can use several gigabytes before it reaches a limit,
  and running time is not limited. Use `timeout` or `Check::on_progress`.
- Escape text from JSON reports and from objects you read before you show it on a web page. It is exactly what the delivery contains.

## Supported versions

Until version 1.0, only the latest release receives fixes.
