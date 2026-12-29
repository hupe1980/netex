use netex::{Check, Report, Severity};

/// Checks the bytes as a file of this name, and that the answer holds together.
pub fn check(name: &str, data: &[u8]) {
    let path = std::env::temp_dir().join(format!("netex-fuzz-{}-{name}", std::process::id()));
    std::fs::write(&path, data).unwrap();
    let run = |threads| Check::new().threads(threads).examples(3).run(&path);
    if let Ok(report) = run(1) {
        holds(&report);
        assert_eq!(report, run(2).unwrap(), "the same whatever the number of threads");
    }
}

fn holds(report: &Report) {
    let errors = report.rules.iter().any(|rule| rule.severity == Severity::Error);
    assert_eq!(report.accepted, !errors);
    for rule in &report.rules {
        assert!(rule.count > 0 && rule.occurrences >= rule.count);
        assert_eq!(rule.findings.len() as u64, rule.count.min(3));
        for finding in &rule.findings {
            assert!(!finding.message.is_empty() && finding.message.len() < 4096);
            assert!(finding.place.line > 0, "{finding:?}");
        }
    }
    for output in [report.to_string(), report.to_json()] {
        assert!(!output.contains(|c: char| c.is_control() && c != '\n'));
    }
}
