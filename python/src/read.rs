//! Reading: elements as Python objects.

use std::{path::PathBuf, sync::Mutex, time::Duration};

use netex::{Date, Error, Kind, Read, Reader, Time};
use pyo3::{
    PyClassInitializer,
    exceptions::{PyTypeError, PyValueError},
    prelude::*,
    types::{PyDate, PyDateAccess, PyDelta, PyDict, PyString, PyType},
};

use crate::raise;

/// An XML element with its complete content.
#[pyclass(frozen, subclass, module = "netex")]
pub(crate) struct Element(netex::Element);

#[pymethods]
impl Element {
    #[getter]
    fn tag(&self) -> &str {
        self.0.tag()
    }

    #[getter]
    fn document(&self) -> &str {
        self.0.document()
    }

    #[getter]
    fn frame(&self, py: Python<'_>) -> PyResult<Option<Py<PyAny>>> {
        self.0.frame().map(|frame| give(py, frame)).transpose()
    }

    #[getter]
    fn id(&self) -> Option<&str> {
        self.0.id()
    }

    #[getter]
    fn version(&self) -> Option<&str> {
        self.0.version()
    }

    #[getter]
    fn text(&self) -> &str {
        self.0.text()
    }

    #[getter]
    fn attributes<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let attributes = PyDict::new(py);
        for (name, value) in self.0.attributes() {
            attributes.set_item(name, value)?;
        }
        Ok(attributes)
    }

    #[getter]
    fn children(&self, py: Python<'_>) -> PyResult<Vec<Py<PyAny>>> {
        self.0.children().map(|child| give(py, child)).collect()
    }

    fn attribute(&self, name: &str) -> Option<&str> {
        self.0.attribute(name)
    }

    fn child(&self, py: Python<'_>, path: &str) -> PyResult<Option<Py<PyAny>>> {
        self.0.child(path).map(|child| give(py, child)).transpose()
    }

    fn all(&self, py: Python<'_>, path: &str) -> PyResult<Vec<Py<PyAny>>> {
        self.0.all(path).into_iter().map(|child| give(py, child)).collect()
    }

    fn value(&self, path: &str) -> Option<&str> {
        self.0.value(path)
    }

    fn reference(&self, path: &str) -> Option<&str> {
        self.0.reference(path)
    }

    fn references(&self, path: &str) -> Vec<&str> {
        self.0.references(path)
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    fn __repr__(&self) -> String {
        format!("{:?}", self.0)
    }
}

/// Converts a value to Python.
trait Give {
    type As;
    fn give(self, py: Python<'_>) -> PyResult<Self::As>;
}

impl Give for Option<&str> {
    type As = Option<String>;
    fn give(self, _: Python<'_>) -> PyResult<Self::As> {
        Ok(self.map(str::to_owned))
    }
}

impl Give for Vec<&str> {
    type As = Vec<String>;
    fn give(self, _: Python<'_>) -> PyResult<Self::As> {
        Ok(self.into_iter().map(str::to_owned).collect())
    }
}

impl Give for bool {
    type As = bool;
    fn give(self, _: Python<'_>) -> PyResult<bool> {
        Ok(self)
    }
}

impl Give for Date {
    type As = Py<PyDate>;
    fn give(self, py: Python<'_>) -> PyResult<Self::As> {
        Ok(PyDate::new(py, self.year(), self.month(), self.day())?.unbind())
    }
}

impl Give for Time {
    type As = Py<PyDelta>;
    fn give(self, py: Python<'_>) -> PyResult<Self::As> {
        let seconds =
            i32::try_from(self.seconds()).map_err(|error| PyValueError::new_err(error.to_string()))?;
        Ok(PyDelta::new(py, 0, seconds, 0, true)?.unbind())
    }
}

impl Give for Option<Date> {
    type As = Option<Py<PyDate>>;
    fn give(self, py: Python<'_>) -> PyResult<Self::As> {
        self.map(|date| date.give(py)).transpose()
    }
}

impl Give for Vec<Date> {
    type As = Vec<Py<PyDate>>;
    fn give(self, py: Python<'_>) -> PyResult<Self::As> {
        self.into_iter().map(|date| date.give(py)).collect()
    }
}

/// A position in WGS 84.
#[pyclass(frozen, get_all, eq, module = "netex")]
#[derive(PartialEq)]
pub(crate) struct Location {
    longitude: f64,
    latitude: f64,
}

#[pymethods]
impl Location {
    fn __repr__(&self) -> String {
        format!("Location(longitude={}, latitude={})", self.longitude, self.latitude)
    }
}

impl Give for Option<netex::Location> {
    type As = Option<Location>;
    fn give(self, _: Python<'_>) -> PyResult<Self::As> {
        Ok(self.map(|location| Location { longitude: location.longitude, latitude: location.latitude }))
    }
}

impl<T: Give> Give for Result<T, Error> {
    type As = T::As;
    fn give(self, py: Python<'_>) -> PyResult<Self::As> {
        self.map_err(raise)?.give(py)
    }
}

/// One stop of a journey.
#[pyclass(frozen, get_all, module = "netex")]
pub(crate) struct StopTime {
    element: Py<PyAny>,
    point: Option<String>,
    stop_point: Option<String>,
    arrival: Option<Py<PyDelta>>,
    departure: Option<Py<PyDelta>>,
}

#[pymethods]
impl StopTime {
    fn __repr__(&self, py: Python<'_>) -> String {
        let show = |time: &Option<Py<PyDelta>>| {
            time.as_ref().map_or("None".into(), |time| time.bind(py).to_string())
        };
        format!("<StopTime arrival={} departure={}>", show(&self.arrival), show(&self.departure))
    }
}

impl Give for Vec<netex::StopTime> {
    type As = Vec<StopTime>;
    fn give(self, py: Python<'_>) -> PyResult<Self::As> {
        let one = |stop: netex::StopTime| {
            Ok(StopTime {
                point: stop.point().map(str::to_owned),
                stop_point: stop.stop_point().map(str::to_owned),
                arrival: stop.arrival.map(|time| time.give(py)).transpose()?,
                departure: stop.departure.map(|time| time.give(py)).transpose()?,
                element: give(py, stop.element)?,
            })
        };
        self.into_iter().map(one).collect()
    }
}

macro_rules! kinds {
    ($($kind:ident { $($value:ident: $type:ty),* } $([$($inner:ident: $of:ident),*])?)*) => {
        $(
            #[pyclass(frozen, extends = Element, module = "netex")]
            pub(crate) struct $kind(netex::$kind);

            // `from_date` is the element FromDate.
            #[allow(clippy::wrong_self_convention)]
            #[pymethods]
            impl $kind {
                #[classattr]
                const _NAMES: &'static [&'static str] = <netex::$kind as Kind>::NAMES;

                $(#[getter] fn $value(&self, py: Python<'_>) -> PyResult<$type> { self.0.$value().give(py) })*

                $($(#[getter] fn $inner(&self, py: Python<'_>) -> PyResult<Vec<Py<$of>>> {
                    self.0.$inner().into_iter().map(|inner| {
                        let base = PyClassInitializer::from(Element((*inner).clone()));
                        Py::new(py, base.add_subclass($of(inner)))
                    }).collect()
                })*)?
            }
        )*

        /// An element as the class for its kind.
        fn give(py: Python<'_>, element: netex::Element) -> PyResult<Py<PyAny>> {
            $(
                if let Some(kind) = element.to::<netex::$kind>() {
                    let base = PyClassInitializer::from(Element(element));
                    return Ok(Py::new(py, base.add_subclass($kind(kind)))?.into_any());
                }
            )*
            Ok(Py::new(py, Element(element))?.into_any())
        }

        pub(crate) fn add(module: &Bound<'_, PyModule>) -> PyResult<()> {
            module.add_class::<Element>()?;
            module.add_class::<Location>()?;
            module.add_class::<StopTime>()?;
            module.add_class::<Elements>()?;
            module.add_class::<Calendar>()?;
            $(module.add_class::<$kind>()?;)*
            module.add_function(wrap_pyfunction!(read, module)?)
        }
    };
}

/// The days on which the journeys of a delivery run.
#[pyclass(frozen, module = "netex")]
pub(crate) struct Calendar(netex::Calendar);

#[pymethods]
impl Calendar {
    #[new]
    fn new(py: Python<'_>, path: PathBuf) -> PyResult<Self> {
        py.detach(|| netex::Calendar::read(path)).map(Self).map_err(raise)
    }

    fn runs(&self, journey: &ServiceJourney, day: &Bound<'_, PyDate>) -> PyResult<bool> {
        let day = Date::new(day.get_year(), day.get_month(), day.get_day());
        day.map_or(Ok(false), |day| self.0.runs(&journey.0, day)).map_err(raise)
    }

    fn dates(&self, py: Python<'_>, journey: &ServiceJourney) -> PyResult<Days> {
        self.0.dates(&journey.0).give(py)
    }

    fn __repr__(&self) -> String {
        format!("{:?}", self.0)
    }
}

type Text = Option<String>;
type Texts = Vec<String>;
type Day = Option<Py<PyDate>>;
type Days = Vec<Py<PyDate>>;

// The most frequent first.
kinds! {
    ServiceJourney {
        name: Text, private_code: Text, transport_mode: Text, line: Text, pattern: Text, operator: Text, day_types: Texts,
        conditions: Texts, times: Vec<StopTime>
    }
    StopPointInJourneyPattern { stop_point: Text, destination_display: Text }
    Quay { name: Text, public_code: Text, location: Option<Location> }
    StopPlace { name: Text, public_code: Text, parent: Text, location: Option<Location> } [quays: Quay]
    ScheduledStopPoint { name: Text, public_code: Text, location: Option<Location> }
    PassengerStopAssignment { stop_point: Text, stop_place: Text, quay: Text }
    ServiceJourneyPattern { name: Text, line: Text, destination_display: Text } [stops: StopPointInJourneyPattern]
    AvailabilityCondition { from_date: Day, to_date: Day, dates: Days, is_available: bool }
    OperatingPeriod { from_date: Day, to_date: Day, dates: Days }
    DayTypeAssignment { day_type: Text, operating_period: Text, date: Day, is_available: bool }
    DayType { name: Text, days_of_week: Text }
    DestinationDisplay { name: Text, front_text: Text }
    Line {
        name: Text, short_name: Text, public_code: Text, private_code: Text, transport_mode: Text, operators: Texts,
        authority: Text
    }
    Operator { name: Text, short_name: Text, public_code: Text }
}

/// An iterator over the objects of a delivery.
#[pyclass(frozen, module = "netex._native")]
pub(crate) struct Elements(Mutex<Reader<netex::Element>>);

#[pymethods]
impl Elements {
    fn __iter__(this: Py<Self>) -> Py<Self> {
        this
    }

    fn __next__(&self, py: Python<'_>) -> PyResult<Option<Py<PyAny>>> {
        loop {
            // Most of the time the next one is there already, and letting go of Python would take longer than taking it.
            let ready = self.0.try_lock().ok().and_then(|mut reader| reader.next_within(Duration::ZERO));
            let next = match ready {
                Some(next) => Some(next),
                None => py.detach(|| {
                    let mut reader = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    reader.next_within(Duration::from_millis(100))
                }),
            };
            match next {
                Some(Some(element)) => return give(py, element.map_err(raise)?).map(Some),
                Some(None) => return Ok(None),
                // Ctrl-C reaches Python only when it is asked.
                None => py.check_signals()?,
            }
        }
    }
}

/// Read an XML document, a folder including subfolders, or a zip archive, object by object.
#[pyfunction]
#[pyo3(signature = (path, only=None, *, threads=0))]
fn read(py: Python<'_>, path: PathBuf, only: Option<Bound<'_, PyAny>>, threads: usize) -> PyResult<Elements> {
    let mut read = Read::new().threads(threads);
    if let Some(only) = only {
        let mut names = Vec::new();
        if only.is_instance_of::<PyString>() || only.is_instance_of::<PyType>() {
            name(&only, &mut names)?;
        } else {
            for only in only.try_iter()? {
                name(&only?, &mut names)?;
            }
        }
        read = read.only(names);
    }
    let reader = py.detach(|| read.open(path)).map_err(raise)?;
    Ok(Elements(Mutex::new(reader)))
}

/// The names of elements that a class or a name asks for.
fn name(only: &Bound<'_, PyAny>, names: &mut Vec<String>) -> PyResult<()> {
    if let Ok(name) = only.extract::<String>() {
        names.push(name);
        return Ok(());
    }
    let of_kind = only.getattr("_NAMES").and_then(|of_kind| of_kind.extract::<Vec<String>>());
    let of_kind = of_kind.map_err(|_| {
        PyTypeError::new_err("only takes names of elements and the classes of kinds, such as netex.Line")
    })?;
    names.extend(of_kind);
    Ok(())
}
