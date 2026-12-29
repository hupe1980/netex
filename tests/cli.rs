//! The command as others see it: output, errors and exit status.
#![cfg(feature = "cli")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::{
    io::Read,
    process::{Command, Output, Stdio},
};

use common::{Folder, archive, data, document};
use serde_json::Value;

fn netex(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_netex")).args(arguments).output().unwrap()
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap()
}

fn path(name: &str) -> String {
    data(name).to_str().unwrap().to_owned()
}

#[test]
fn the_exit_status_is_the_verdict() {
    let good = netex(&["check", &path("good")]);
    assert_eq!(good.status.code(), Some(0));
    assert_eq!(text(&good.stdout), "Accepted: nothing found\n2 documents, 4 kB, 20 objects, 9 references\n");
    assert!(good.stderr.is_empty());

    let broken = netex(&["check", &path("broken")]);
    assert_eq!(broken.status.code(), Some(1));
    assert!(!text(&broken.stdout).contains('\x1b'), "no colours in a file");
    assert!(broken.stderr.is_empty());

    let missing = netex(&["check", "nowhere.zip"]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(missing.stdout.is_empty());
    assert!(text(&missing.stderr).starts_with("netex: nowhere.zip: "));
    assert_eq!(netex(&["chekc"]).status.code(), Some(2));
}

#[test]
fn the_report_says_what_where_and_why() {
    let report = netex(&["check", &path("broken/line-1.xml"), "--allow", "ref-missing"]);
    let expected = "error[ref-missing]: A reference points to an object that is not in the delivery (allowed)\n  \
                    line-1.xml:11:11  in Line ex:Line:1\n    \
                    <OperatorRef ref=\"ex:Operator:1\" version=\"1\"/>\n    \
                    no object ex:Operator:1\n";
    assert!(text(&report.stdout).contains(expected), "{}", text(&report.stdout));
}

#[test]
fn rules_are_allowed_and_denied_by_name() {
    let folder = Folder::with(&[("a.xml", document("<LineRef ref='x' version='1'/><LineRef ref='y'/>"))]);
    let path = folder.0.to_str().unwrap();
    let status = |options: &[&str]| netex(&[&["check", path], options].concat()).status.code();
    assert_eq!(status(&[]), Some(1));
    assert_eq!(status(&["--allow", "ref-missing"]), Some(0));
    assert_eq!(status(&["--allow", "ref-missing", "--deny", "ref-external"]), Some(1));
    assert_eq!(status(&["--allow", "ref-missing,id-duplicate", "--allow=days-none"]), Some(0));
    assert_eq!(status(&["--allow", "ref-missing=1"]), Some(0));
    assert_eq!(status(&["--allow", "ref-missing=0"]), Some(1));
    assert_eq!(status(&["--allow", "ref-missing=many"]), Some(2));
    assert_eq!(status(&["--allow", "unreadable"]), Some(2));
    let wrong = netex(&["check", path, "--allow", "ref-mising"]);
    assert_eq!(wrong.status.code(), Some(2));
    assert!(text(&wrong.stderr).contains("did you mean ref-missing?"), "{}", text(&wrong.stderr));
}

#[test]
fn every_rule_explains_itself() {
    let rules = netex(&["rules"]);
    let rules: Vec<&str> = text(&rules.stdout).lines().collect();
    assert_eq!(rules.len(), netex::Rule::ALL.len());
    for rule in rules {
        let name = rule.split_whitespace().next().unwrap();
        let explained = netex(&["explain", name]);
        assert_eq!(explained.status.code(), Some(0));
        assert!(text(&explained.stdout).contains("\n\nSource: "), "{name}");
    }
}

#[test]
fn json_follows_the_schema() {
    let schema = include_str!("../schema/report.schema.json");
    let schema: Value = serde_json::from_str(schema).unwrap();
    // In an archive a name can hold what a file system would not take.
    let name = "a \"\\\n\u{1}é😀.xml";
    let content = document("<LineRef ref='&quot;\\&#10;😀' version='1'/>");
    let folder = Folder::with(&[("hostile.zip", archive(&[(name, content)]))]);
    let hostile = folder.0.join("hostile.zip").to_str().unwrap().to_owned();
    for path in [path("good"), path("broken"), hostile.clone()] {
        let output = netex(&["check", &path, "--format", "json"]);
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        conforms(&schema, &schema, &report, "report");
        assert_eq!(report["accepted"], output.status.success());
        // No field that the schema does not know.
        if report["rules"].as_array().is_some_and(|rules| !rules.is_empty()) {
            let known = |of: &Value, value: &Value| {
                let (of, value) = (of["properties"].as_object().unwrap(), value.as_object().unwrap());
                assert!(of.keys().eq(value.keys()), "{:?}", value.keys());
            };
            known(&schema, &report);
            known(&schema["$defs"]["rule"], &report["rules"][0]);
            known(&schema["$defs"]["finding"], &report["rules"][0]["findings"][0]);
        }
    }
    let output = netex(&["check", &hostile, "--format", "json"]);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let finding = &report["rules"][0]["findings"][0];
    assert_eq!(finding["document"], name);
    assert_eq!(finding["message"], "no object \"\\\n😀");
    let examples = schema["$defs"]["rule"]["properties"]["rule"]["examples"].as_array().unwrap();
    assert!(netex::Rule::ALL.iter().map(|rule| rule.name()).eq(examples.iter().filter_map(Value::as_str)));
}

/// As much of JSON Schema as the schema of the report uses.
fn conforms(root: &Value, schema: &Value, value: &Value, at: &str) {
    for (word, of) in schema.as_object().unwrap() {
        match word.as_str() {
            "$ref" => {
                let name = of.as_str().unwrap().strip_prefix("#/$defs/").unwrap();
                conforms(root, &root["$defs"][name], value, at);
            }
            "type" => {
                let is = |name: &Value| match name.as_str().unwrap() {
                    "object" => value.is_object(),
                    "array" => value.is_array(),
                    "string" => value.is_string(),
                    "boolean" => value.is_boolean(),
                    "integer" => value.is_u64(),
                    "null" => value.is_null(),
                    other => panic!("{other}"),
                };
                assert!(of.as_array().map_or_else(|| is(of), |names| names.iter().any(is)), "{at}: {value}");
            }
            "const" => assert_eq!(of, value, "{at}"),
            "enum" => assert!(of.as_array().unwrap().contains(value), "{at}: {value}"),
            "minimum" => assert!(value.as_u64() >= of.as_u64(), "{at}: {value}"),
            "required" => {
                for name in of.as_array().unwrap() {
                    assert!(value.get(name.as_str().unwrap()).is_some(), "{at}: no {name}");
                }
            }
            "properties" => {
                for (name, of) in of.as_object().unwrap() {
                    if let Some(value) = value.get(name) {
                        conforms(root, of, value, &format!("{at}.{name}"));
                    }
                }
            }
            "additionalProperties" => {
                value.as_object().unwrap().values().for_each(|value| conforms(root, of, value, at));
            }
            "items" => value.as_array().unwrap().iter().for_each(|value| conforms(root, of, value, at)),
            "$schema" | "$id" | "$defs" | "title" | "description" | "examples" => {}
            other => panic!("the test does not know {other}"),
        }
    }
}

#[test]
fn a_reader_that_leaves_early_is_no_error() {
    let folder = Folder::with(&[(
        "a.xml",
        document(&(0..9_000).map(|n| format!("<LineRef ref='{n}' version='1'/>\n")).collect::<String>()),
    )]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_netex"))
        .args(["check", folder.0.to_str().unwrap(), "--examples", "9000"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let mut errors = String::new();
    child.stderr.take().unwrap().read_to_string(&mut errors).unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(1), "the verdict stands");
    assert_eq!(errors, "");
}

#[test]
fn a_message_names_the_path_without_obeying_it() {
    let output = netex(&["check", "\u{1b}[2Jx"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(!output.stderr.contains(&0x1b));
}

/// The site is part of the repository, not of the crate.
#[test]
fn the_documentation_says_what_the_command_says() {
    let site = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("site");
    let read = |name: &str| std::fs::read_to_string(site.join(name)).unwrap();
    assert_eq!(read("static/report.schema.json"), include_str!("../schema/report.schema.json"));
    let (page, readme) = (read("content/docs/rules.md"), include_str!("../README.md"));
    for rule in netex::Rule::ALL {
        let heading = format!("\n## {rule}\n\n**{}.** By default: {}.\n\n", rule.title(), rule.severity());
        assert!(page.contains(&format!("{heading}{}", rule.explanation())), "{rule}");
        assert!(page.contains(&format!("*Source: {}*", rule.source())), "{rule}");
        let row = readme.lines().find(|line| line.starts_with(&format!("| `{rule}` |"))).unwrap();
        assert!(row.ends_with(&format!("| {} |", rule.severity())), "{row}");
    }
}
