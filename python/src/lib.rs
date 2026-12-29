//! The native module behind the Python package `netex`. It converts types and nothing else.
// `pyo3` has no documentation to give to what its macros write.
#![allow(missing_docs)]

mod read;

use std::{collections::HashMap, ffi::OsString, ops::ControlFlow, path::PathBuf};

use netex::{Check, Error, Rule};
use pyo3::{
    exceptions::{PyException, PyOSError, PyValueError},
    prelude::*,
};

pyo3::create_exception!(netex, NetexError, PyException, "The delivery could not be checked or read.");

pyo3::create_exception!(
    netex,
    UnreadableError,
    NetexError,
    "While reading: a document could not be read to its end. The next object is from the next document."
);

/// A rule of the check.
#[pyclass(frozen, get_all, eq, module = "netex", name = "Rule")]
#[derive(PartialEq)]
struct PyRule {
    name: &'static str,
    severity: &'static str,
    title: &'static str,
    explanation: &'static str,
    source: &'static str,
}

#[pymethods]
impl PyRule {
    fn __repr__(&self) -> String {
        format!("<Rule {} ({})>", self.name, self.severity)
    }
}

/// One problem in the delivery.
#[pyclass(frozen, get_all, eq, module = "netex")]
#[derive(PartialEq)]
struct Finding {
    rule: &'static str,
    severity: &'static str,
    allowed: bool,
    message: String,
    occurrences: u64,
    document: String,
    line: u64,
    column: u64,
    tag: String,
    object: Option<String>,
}

#[pymethods]
impl Finding {
    fn __repr__(&self) -> String {
        format!(
            "<Finding {} {:?}:{}:{} {:?}>",
            self.rule, self.document, self.line, self.column, self.message
        )
    }
}

/// The findings of one rule.
#[pyclass(frozen, get_all, module = "netex")]
struct RuleReport {
    rule: &'static str,
    severity: &'static str,
    allowed: bool,
    allowed_up_to: Option<u64>,
    title: &'static str,
    count: u64,
    occurrences: u64,
    elements: HashMap<String, u64>,
    findings: Vec<Py<Finding>>,
}

#[pymethods]
impl RuleReport {
    fn __repr__(&self) -> String {
        format!("<RuleReport {} ({}): {}>", self.rule, self.severity, self.count)
    }
}

/// The result of a check.
#[pyclass(frozen, module = "netex")]
struct Report {
    report: netex::Report,
    /// The rules with findings, the most severe first.
    #[pyo3(get)]
    rules: Vec<Py<RuleReport>>,
}

#[pymethods]
impl Report {
    #[getter]
    fn accepted(&self) -> bool {
        self.report.accepted
    }

    #[getter]
    fn documents(&self) -> u64 {
        self.report.documents
    }

    #[getter]
    fn bytes(&self) -> u64 {
        self.report.bytes
    }

    #[getter]
    fn objects(&self) -> u64 {
        self.report.objects
    }

    #[getter]
    fn references(&self) -> u64 {
        self.report.references
    }

    #[getter]
    fn unchecked_references(&self) -> u64 {
        self.report.unchecked_references
    }

    #[getter]
    fn left_out(&self) -> Vec<String> {
        self.report.left_out.clone()
    }

    /// The findings of all rules.
    #[getter]
    fn findings(&self, py: Python<'_>) -> Vec<Py<Finding>> {
        let of_rule = |rule: &Py<RuleReport>| {
            rule.get().findings.iter().map(|finding| finding.clone_ref(py)).collect::<Vec<_>>()
        };
        self.rules.iter().flat_map(of_rule).collect()
    }

    /// The report as JSON.
    fn to_json(&self) -> String {
        self.report.to_json()
    }

    fn __str__(&self) -> String {
        self.report.to_string()
    }

    fn __repr__(&self) -> String {
        let verdict = if self.report.accepted { "accepted" } else { "not accepted" };
        format!(
            "<Report {verdict}, {} documents, {} rules with findings>",
            self.report.documents,
            self.rules.len()
        )
    }
}

impl Report {
    fn new(py: Python<'_>, report: netex::Report) -> PyResult<Self> {
        let rules = report.rules.iter().map(|of_rule| {
            let (rule, severity, allowed) = (of_rule.rule.name(), of_rule.severity.name(), of_rule.allowed);
            let findings = of_rule.findings.iter().map(|finding| {
                let place = &finding.place;
                Py::new(
                    py,
                    Finding {
                        rule,
                        severity,
                        allowed,
                        message: finding.message.clone(),
                        occurrences: finding.occurrences,
                        document: place.document.clone(),
                        line: place.line,
                        column: place.column,
                        tag: place.tag.clone(),
                        object: place.object.clone(),
                    },
                )
            });
            let rule_report = RuleReport {
                rule,
                severity,
                allowed,
                allowed_up_to: of_rule.allowed_up_to,
                title: of_rule.rule.title(),
                count: of_rule.count,
                occurrences: of_rule.occurrences,
                elements: of_rule.elements.iter().cloned().collect(),
                findings: findings.collect::<PyResult<_>>()?,
            };
            Py::new(py, rule_report)
        });
        let rules = rules.collect::<PyResult<_>>()?;
        Ok(Self { report, rules })
    }
}

/// Check an XML document, a folder including subfolders, or a zip archive.
#[pyfunction]
#[pyo3(signature = (path, *, allow=Vec::new(), deny=Vec::new(), examples=5, threads=0))]
fn check(
    py: Python<'_>,
    path: PathBuf,
    allow: Vec<String>,
    deny: Vec<String>,
    examples: usize,
    threads: usize,
) -> PyResult<Report> {
    let allow = allow.iter().map(|text| netex::cli::allowance(text).map_err(PyValueError::new_err));
    let allow = allow.collect::<PyResult<Vec<_>>>()?;
    let deny = deny
        .iter()
        .map(|name| name.parse::<Rule>().map_err(|error| PyValueError::new_err(error.to_string())))
        .collect::<PyResult<Vec<_>>>()?;
    let mut raised = None;
    let result = py.detach(|| {
        // Ctrl-C reaches Python only when it is asked.
        let mut check =
            Check::new().examples(examples).threads(threads).on_progress(|_| {
                match Python::attach(|py| py.check_signals()) {
                    Ok(()) => ControlFlow::Continue(()),
                    Err(error) => {
                        raised = Some(error);
                        ControlFlow::Break(())
                    }
                }
            });
        for (rule, most) in allow {
            check = match most {
                Some(most) => check.allow_up_to(rule, most),
                None => check.allow(rule),
            };
        }
        for rule in deny {
            check = check.deny(rule);
        }
        check.run(path)
    });
    if let Some(error) = raised {
        return Err(error);
    }
    result.map_err(raise).and_then(|report| Report::new(py, report))
}

/// `OSError` picks its subclass by the number, such as `FileNotFoundError`.
fn raise(error: Error) -> PyErr {
    match &error {
        Error::Open { path, error: reason, .. } if reason.raw_os_error().is_some() => {
            let text = reason.to_string();
            let text = text.split(" (os error").next().map(str::to_owned);
            PyOSError::new_err((reason.raw_os_error(), text, path.clone().into_os_string()))
        }
        Error::Unreadable { document, line, column, .. } => {
            let raised = UnreadableError::new_err(error.to_string());
            Python::attach(|py| {
                let value = raised.value(py);
                let set = value.setattr("document", document);
                let set = set.and_then(|()| value.setattr("line", line));
                set.and_then(|()| value.setattr("column", column))
            })
            .map_or_else(|error| error, |()| raised)
        }
        Error::NotAllowable(_) | Error::Invalid { .. } | Error::NoDays { .. } => {
            PyValueError::new_err(error.to_string())
        }
        _ => NetexError::new_err(error.to_string()),
    }
}

/// Run the command `netex` and give its exit status.
#[pyfunction]
fn main(py: Python<'_>, arguments: Vec<OsString>) -> u8 {
    py.detach(|| netex::cli::run(arguments))
}

#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add("__version__", env!("CARGO_PKG_VERSION"))?;
    module.add("NetexError", module.py().get_type::<NetexError>())?;
    module.add("UnreadableError", module.py().get_type::<UnreadableError>())?;
    read::add(module)?;
    let rules = Rule::ALL.iter().map(|rule| PyRule {
        name: rule.name(),
        severity: rule.severity().name(),
        title: rule.title(),
        explanation: rule.explanation(),
        source: rule.source(),
    });
    module.add("rules", rules.collect::<Vec<_>>())?;
    module.add_class::<PyRule>()?;
    module.add_class::<Finding>()?;
    module.add_class::<RuleReport>()?;
    module.add_class::<Report>()?;
    module.add_function(wrap_pyfunction!(check, module)?)?;
    module.add_function(wrap_pyfunction!(main, module)?)
}
