+++
title = "Continuous integration"
description = "Stop broken NeTEx deliveries before they are published, with GitHub Actions, GitLab CI or any other pipeline."
weight = 5

[extra]
group = "Check"
seo_title = "Validate NeTEx in CI with GitHub Actions and GitLab"
+++

`netex check` ends with [status 1](@/docs/command-line.md#exit-status) if a delivery is not accepted, which fails the job. Run it
between the export and the publication.

## GitHub Actions

```yaml
- uses: astral-sh/setup-uv@v10
- run: uvx netex check delivery.zip
```

## GitLab CI

This job also keeps the JSON report, even if the check fails:

```yaml
netex:
  image: ghcr.io/astral-sh/uv:debian-slim
  script:
    - uvx netex check delivery.zip --format json > report.json
  artifacts:
    when: always
    paths: [report.json]
```

## Keep results stable

New versions may add rules, which can fail a pipeline that passed before. Pin the version and update it deliberately:

```sh
uvx netex@0.1.0 check delivery.zip
```

## Introduce it step by step

An existing delivery may have findings that you cannot fix at once. Allow those rules first, so that every new kind of error
fails the job:

```sh
netex check delivery.zip --allow id-duplicate,location-invalid
```

Allowed findings stay in the report. To also catch new errors of a rule that you allow, give the number of findings you have now:

```sh
netex check delivery.zip --allow ref-missing=120
```

The job fails with the 121st finding. Lower the number as you fix them, and remove the rule when none are left.
