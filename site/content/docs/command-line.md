+++
title = "Command line"
description = "Commands, options, exit status and JSON report of the netex command."
weight = 4

[extra]
group = "Check"
seo_title = "NeTEx command line validator: options and JSON report"
+++

| Command | Purpose |
|---|---|
| `netex check PATH` | Check an XML document, a folder or a zip archive |
| `netex rules` | List all rules |
| `netex explain RULE` | Explain a rule: why it matters, how to fix it, and what it is based on |

## Options

These options belong to `netex check`:

| Option | Default | Effect |
|---|---|---|
| `--allow RULE` | | Report a rule but accept its findings |
| `--allow RULE=COUNT` | | Accept up to `COUNT` findings; more are an error, even for a warning |
| `--deny RULE` | | Treat a rule as an error |
| `--examples N` | 5 | Findings to show per rule; all are counted |
| `--format text\|json` | `text` | Format of the report |
| `--threads N` | 0 | Documents to read in parallel; 0 means one per core |

`--allow` and `--deny` can be repeated, or take several rules separated by commas.

## Exit status

| Status | Meaning |
|---|---|
| 0 | Accepted: no errors, apart from allowed ones |
| 1 | Not accepted |
| 2 | No verdict: the delivery could not be opened, a limit was exceeded, or the command was used incorrectly |

A truncated or malformed document is an error in the delivery, so the status is 1.

## JSON report

```sh
netex check delivery.zip --format json > report.json
```

The report goes to standard output, messages go to standard error. The same delivery always gives the same report, byte for
byte, so you can compare reports over time.

This is a report, shortened to one finding, formatted with `jq .`:

```json
{
  "format": 1,
  "accepted": false,
  "documents": 2,
  "bytes": 4154,
  "objects": 19,
  "references": 9,
  "unchecked_references": 0,
  "left_out": [],
  "rules": [
    {
      "rule": "ref-missing",
      "severity": "error",
      "allowed": false,
      "allowed_up_to": null,
      "title": "A reference points to an object that is not in the delivery",
      "count": 1,
      "occurrences": 1,
      "elements": { "OperatorRef": 1 },
      "findings": [
        {
          "message": "no object ex:Operator:1",
          "occurrences": 1,
          "document": "line-1.xml",
          "line": 10,
          "column": 11,
          "tag": "<OperatorRef ref=\"ex:Operator:1\" version=\"1\"/>",
          "object": "Line ex:Line:1"
        }
      ]
    }
  ]
}
```

| Field | Meaning |
|---|---|
| `count` | Distinct findings of the rule |
| `occurrences` | How often they occur in total |
| `elements` | For the rules about references: findings per kind of reference |
| `findings` | The most frequent findings, up to `--examples` |
| `unchecked_references`, `left_out` | [What was not checked](@/docs/limits.md#what-is-not-checked) |

The [JSON schema](https://hupe1980.github.io/netex/report.schema.json) describes every field. New fields may be added at any time.
The number in `format` changes if a field is removed or changes its meaning.

To print one line per finding:

```sh
jq -r '.rules[] | .rule as $rule | .findings[] | "\(.document):\(.line): \($rule): \(.message)"' report.json
```
