+++
title = "Schema validation"
description = "Validate NeTEx against its XML schema with xmllint, and see what the schema covers and what netex adds."
weight = 6

[extra]
group = "Check"
seo_title = "NeTEx XML schema (XSD) validation with xmllint"
+++

The NeTEx XML schema defines which elements exist, their order and their types. `netex` does not repeat this check, because
[`xmllint`](https://gnome.pages.gitlab.gnome.org/libxml2/xmllint.html) already does it well. Use both.

## Run xmllint

```sh
git clone --depth 1 --branch v2.0.0 https://github.com/TransmodelEcosystem/NeTEx
xmllint --noout --huge --schema NeTEx/xsd/NeTEx_publication.xsd line-1.xml
```

Use the schema version that your documents state in `PublicationDelivery/@version`. `xmllint` loads each document completely
into memory.

## What each tool finds

| Problem | Schema | `netex` |
|---|---|---|
| Unknown element, missing required element, wrong order | Yes | No |
| Wrong type of value | Yes | Only positions, and dates and times that a rule needs |
| Object defined twice in a document | Yes | Yes |
| Reference to an object that is not in the same document | Yes | Yes, and it tells whether another document has it |
| Reference to an object that is nowhere in the delivery | No | Yes |
| Impossible days, periods, times or positions | No | Yes |

The schema looks at one document at a time. It rejects every reference with `version` to another document, whether or not the object
exists. `netex` tells the two cases apart: [`ref-outside`](@/docs/rules.md#ref-outside) if the object exists, and
[`ref-missing`](@/docs/rules.md#ref-missing) if it does not.
