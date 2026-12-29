import builtins
from collections.abc import Sequence
from datetime import date, timedelta
from os import PathLike
from typing import Generic, Literal, Self, TypeVar, final, overload

from typing_extensions import disjoint_base

__all__ = [
    "AvailabilityCondition",
    "Calendar",
    "DayType",
    "DayTypeAssignment",
    "DestinationDisplay",
    "Element",
    "Elements",
    "Finding",
    "Line",
    "Location",
    "NetexError",
    "OperatingPeriod",
    "Operator",
    "PassengerStopAssignment",
    "Quay",
    "Report",
    "Rule",
    "RuleReport",
    "ScheduledStopPoint",
    "ServiceJourney",
    "ServiceJourneyPattern",
    "StopPlace",
    "StopPointInJourneyPattern",
    "StopTime",
    "UnreadableError",
    "__version__",
    "check",
    "main",
    "read",
    "rules",
]

_E = TypeVar("_E", bound=Element)

__version__: str
rules: list[Rule]

class NetexError(Exception):
    """The delivery could not be checked or read."""

class UnreadableError(NetexError):
    """While reading: a document could not be read to the end."""

    document: str
    """The name of the document inside the delivery."""
    line: int
    """The line, from 1; 0 if it is not known."""
    column: int
    """The column in characters, from 1."""

@final
class Rule:
    """A rule of the check."""

    @property
    def name(self) -> str:
        """The stable name, such as ``ref-missing``."""
    @property
    def severity(self) -> Literal["error", "warning", "note"]:
        """The default severity."""
    @property
    def title(self) -> str:
        """What is wrong, in one sentence."""
    @property
    def explanation(self) -> str:
        """Why it matters and how to fix it."""
    @property
    def source(self) -> str:
        """Where the standard says so."""
    def __eq__(self, other: builtins.object, /) -> bool: ...
    def __ne__(self, other: builtins.object, /) -> bool: ...
    __hash__ = None  # type: ignore[assignment]

@final
class Finding:
    """One problem in the delivery."""

    @property
    def rule(self) -> str:
        """The name of the rule."""
    @property
    def severity(self) -> Literal["error", "warning", "note"]:
        """The severity in this check."""
    @property
    def allowed(self) -> bool:
        """Whether the check was told to accept it."""
    @property
    def message(self) -> str:
        """What is wrong here, including the values."""
    @property
    def occurrences(self) -> int:
        """How many references to the same object, or journeys between the same stops, it is."""
    @property
    def document(self) -> str:
        """The name of the document inside the delivery."""
    @property
    def line(self) -> int:
        """The line, from 1; 0 if the place could not be found again."""
    @property
    def column(self) -> int:
        """The column in characters, from 1."""
    @property
    def tag(self) -> str:
        """The start tag there, shortened if it is long."""
    @property
    def object(self) -> str | None:
        """Kind and identifier of the innermost object around the place."""
    def __eq__(self, other: builtins.object, /) -> bool: ...
    def __ne__(self, other: builtins.object, /) -> bool: ...
    __hash__ = None  # type: ignore[assignment]

@final
class RuleReport:
    """The findings of one rule."""

    @property
    def rule(self) -> str:
        """The name of the rule."""
    @property
    def severity(self) -> Literal["error", "warning", "note"]:
        """The severity in this check."""
    @property
    def allowed(self) -> bool:
        """Whether it is accepted because the check was told to. The verdict ignores it then."""
    @property
    def allowed_up_to(self) -> int | None:
        """How many findings were allowed, if a number was given."""
    @property
    def title(self) -> str:
        """What is wrong, in one sentence."""
    @property
    def count(self) -> int:
        """How many distinct findings there are."""
    @property
    def occurrences(self) -> int:
        """How often they occur in total."""
    @property
    def elements(self) -> dict[str, int]:
        """For rules about references: findings per kind of reference, such as ``QuayRef``."""
    @property
    def findings(self) -> list[Finding]:
        """The most frequent findings, up to ``examples``."""

@final
class Report:
    """The result of a check. ``str(report)`` is the report for people."""

    @property
    def accepted(self) -> bool:
        """Whether the delivery has no errors, apart from allowed ones."""
    @property
    def documents(self) -> int:
        """Documents read to the end."""
    @property
    def bytes(self) -> int:
        """Bytes of XML read."""
    @property
    def objects(self) -> int:
        """Elements with an identifier."""
    @property
    def references(self) -> int:
        """References to objects."""
    @property
    def unchecked_references(self) -> int:
        """References to passing times, calls or notice assignments in other documents."""
    @property
    def left_out(self) -> list[str]:
        """Files that were skipped because they are not documents."""
    @property
    def rules(self) -> list[RuleReport]:
        """The rules with findings, the most severe first."""
    @property
    def findings(self) -> list[Finding]:
        """The findings of all rules."""
    def to_json(self) -> str:
        """The report as JSON."""

def check(
    path: str | PathLike[str],
    *,
    allow: Sequence[str] = ...,
    deny: Sequence[str] = ...,
    examples: int = 5,
    threads: int = 0,
) -> Report:
    """Check an XML document, a folder including subfolders, or a zip archive.

    ``allow`` lists rules to report but accept: all findings, or up to a number with
    ``"ref-missing=120"``. ``deny`` lists rules to treat as errors. ``examples``
    is the number of findings to report per rule; all are counted. ``threads=0`` means one
    thread per core.

    Problems *inside* the delivery are in the report. Raises ``OSError`` if the delivery cannot
    be opened, ``ValueError`` for an unknown rule, and ``NetexError`` if there is no verdict for
    another reason.
    """

@disjoint_base
class Element:
    """An XML element with its complete content.

    Only comments, processing instructions and white space between elements are left out.
    ``str(element)`` is XML that parses to the same element. Paths are element names separated
    by ``/``, such as ``Centroid/Location/Latitude``.
    """

    @property
    def tag(self) -> str:
        """The name of the element, such as ``ServiceJourney``, without a namespace prefix."""
    @property
    def document(self) -> str:
        """The name of the document inside the delivery."""
    @property
    def frame(self) -> Element | None:
        """The surrounding frame with its own properties, such as the time zone.

        For the outermost frame this is the PublicationDelivery.
        """
    @property
    def id(self) -> str | None:
        """The attribute ``id``."""
    @property
    def version(self) -> str | None:
        """The attribute ``version``."""
    @property
    def text(self) -> str:
        """The text of the element up to its first child element, trimmed."""
    @property
    def attributes(self) -> dict[str, str]:
        """All attributes, as written."""
    @property
    def children(self) -> list[Element]:
        """The child elements."""
    def attribute(self, name: str) -> str | None:
        """An attribute."""
    def child(self, path: str) -> Element | None:
        """The first element at a path."""
    def all(self, path: str) -> list[Element]:
        """Every element at a path."""
    def value(self, path: str) -> str | None:
        """The text of the first element at a path; None if there is no such element."""
    def reference(self, path: str) -> str | None:
        """The identifier in the attribute ``ref`` of the first element at a path."""
    def references(self, path: str) -> list[str]:
        """The identifiers in the attribute ``ref`` of all elements at a path."""

@final
class Location:
    """A position in WGS 84, in degrees."""

    @property
    def longitude(self) -> float:
        """Degrees east."""
    @property
    def latitude(self) -> float:
        """Degrees north."""
    def __eq__(self, other: builtins.object, /) -> bool: ...
    def __ne__(self, other: builtins.object, /) -> bool: ...
    __hash__ = None  # type: ignore[assignment]

@final
class StopTime:
    """One stop of a journey. Times count from the start of the first day of the journey."""

    @property
    def element(self) -> Element:
        """The TimetabledPassingTime or Call with its complete content."""
    @property
    def point(self) -> str | None:
        """Identifier of the ``StopPointInJourneyPattern``, used by passing times."""
    @property
    def stop_point(self) -> str | None:
        """Identifier of the ``ScheduledStopPoint``, used by calls."""
    @property
    def arrival(self) -> timedelta | None:
        """When the vehicle arrives."""
    @property
    def departure(self) -> timedelta | None:
        """When it departs."""

@final
class ServiceJourney(Element):
    """A passenger journey that runs on each of its operating days."""

    @property
    def name(self) -> str | None:
        """The name."""
    @property
    def private_code(self) -> str | None:
        """The internal number."""
    @property
    def transport_mode(self) -> str | None:
        """The mode, such as ``bus``, ``rail`` or ``tram``."""
    @property
    def line(self) -> str | None:
        """Identifier of the line. Many deliveries state it only on the pattern."""
    @property
    def pattern(self) -> str | None:
        """Identifier of the pattern."""
    @property
    def operator(self) -> str | None:
        """Identifier of the operator."""
    @property
    def day_types(self) -> list[str]:
        """Identifiers of the day types on which it runs."""
    @property
    def conditions(self) -> list[str]:
        """Identifiers of its availability conditions, which some deliveries use, not day types."""
    @property
    def times(self) -> list[StopTime]:
        """The stops with their times, from passing times or calls. Day offsets are included.

        Raises ``ValueError`` if a time is malformed.
        """

@final
class Calendar:
    """The days on which the journeys of a delivery run.

    Reads the calendar of an XML document, a folder including subfolders, or a zip archive.

    A journey runs on the days of all its day types. If it has availability conditions as well,
    they restrict these days; if it has only conditions, their days count. The validity of lines
    and frames is not applied.
    """

    def __new__(cls, path: str | PathLike[str]) -> Self: ...
    def runs(self, journey: ServiceJourney, day: date) -> bool:
        """Whether a journey runs on a day.

        Raises ``ValueError`` if the delivery does not say it, or in a way that is not supported,
        such as by holidays.
        """
    def dates(self, journey: ServiceJourney) -> list[date]:
        """The days on which a journey runs, in their order.

        Raises ``ValueError`` as ``runs`` does, and if there is no first or no last day.
        """

@final
class StopPointInJourneyPattern(Element):
    """One stop of a ``ServiceJourneyPattern``. Passing times refer to it, not to the stop."""

    @property
    def stop_point(self) -> str | None:
        """Identifier of the scheduled stop point."""
    @property
    def destination_display(self) -> str | None:
        """Identifier of the destination display from here on, if it changes."""

@final
class Quay(Element):
    """A platform, a bus stop, a berth: where passengers board."""

    @property
    def name(self) -> str | None:
        """The name."""
    @property
    def public_code(self) -> str | None:
        """The code passengers know."""
    @property
    def location(self) -> Location | None:
        """The position."""

@final
class StopPlace(Element):
    """A place with one or more quays: a station, a pair of bus stops."""

    @property
    def name(self) -> str | None:
        """The name."""
    @property
    def public_code(self) -> str | None:
        """The code passengers know."""
    @property
    def parent(self) -> str | None:
        """Identifier of the stop place this one belongs to."""
    @property
    def location(self) -> Location | None:
        """The position."""
    @property
    def quays(self) -> list[Quay]:
        """Its quays."""

@final
class ScheduledStopPoint(Element):
    """A stop as used in timetables.

    A ``PassengerStopAssignment`` links it to a stop place or quay.
    """

    @property
    def name(self) -> str | None:
        """The name."""
    @property
    def public_code(self) -> str | None:
        """The code passengers know."""
    @property
    def location(self) -> Location | None:
        """The position."""

@final
class PassengerStopAssignment(Element):
    """Links a ``ScheduledStopPoint`` to a stop place or quay."""

    @property
    def stop_point(self) -> str | None:
        """Identifier of the scheduled stop point."""
    @property
    def stop_place(self) -> str | None:
        """Identifier of the stop place."""
    @property
    def quay(self) -> str | None:
        """Identifier of the quay."""

@final
class ServiceJourneyPattern(Element):
    """The sequence of stops that journeys follow."""

    @property
    def name(self) -> str | None:
        """The name."""
    @property
    def line(self) -> str | None:
        """Identifier of the line."""
    @property
    def destination_display(self) -> str | None:
        """Identifier of the destination display at its start."""
    @property
    def stops(self) -> list[StopPointInJourneyPattern]:
        """Its stops, in their order."""

@final
class AvailabilityCondition(Element):
    """The days on which something is valid or not."""

    @property
    def from_date(self) -> date | None:
        """The first day."""
    @property
    def to_date(self) -> date | None:
        """The last day, included."""
    @property
    def dates(self) -> list[date]:
        """The active days, as for an ``OperatingPeriod``."""
    @property
    def is_available(self) -> bool:
        """Whether something is valid on these days, or not valid. True unless stated."""

@final
class OperatingPeriod(Element):
    """All or some of the days between two dates. Includes ``UicOperatingPeriod``."""

    @property
    def from_date(self) -> date | None:
        """The first day."""
    @property
    def to_date(self) -> date | None:
        """The last day, included."""
    @property
    def dates(self) -> list[date]:
        """The active days: every day whose bit is 1.

        As in the standard, days without a bit are active too, and so is every day if there are
        no bits. Raises ``ValueError`` if a bound is missing.
        """

@final
class DayTypeAssignment(Element):
    """Assigns a ``DayType`` to a date or to the days of a period."""

    @property
    def day_type(self) -> str | None:
        """Identifier of the day type."""
    @property
    def operating_period(self) -> str | None:
        """Identifier of the operating period."""
    @property
    def date(self) -> date | None:
        """The date."""
    @property
    def is_available(self) -> bool:
        """Whether the days are added to the day type or removed from it. True unless stated."""

@final
class DayType(Element):
    """A type of day, such as school days. ``DayTypeAssignment``s define its dates."""

    @property
    def name(self) -> str | None:
        """The name."""
    @property
    def days_of_week(self) -> str | None:
        """Days of the week, such as ``Monday Tuesday``, as written."""

@final
class DestinationDisplay(Element):
    """The destination shown on the vehicle."""

    @property
    def name(self) -> str | None:
        """The name."""
    @property
    def front_text(self) -> str | None:
        """The text on the front of the vehicle."""

@final
class Line(Element):
    """A line, as passengers know it."""

    @property
    def name(self) -> str | None:
        """The name."""
    @property
    def short_name(self) -> str | None:
        """The short name."""
    @property
    def public_code(self) -> str | None:
        """The number or letter passengers know."""
    @property
    def private_code(self) -> str | None:
        """The internal number."""
    @property
    def transport_mode(self) -> str | None:
        """The mode, such as ``bus``, ``rail`` or ``tram``."""
    @property
    def operators(self) -> list[str]:
        """Identifiers of the operators, the main one first."""
    @property
    def authority(self) -> str | None:
        """Identifier of the authority."""

@final
class Operator(Element):
    """A company that operates vehicles."""

    @property
    def name(self) -> str | None:
        """The name."""
    @property
    def short_name(self) -> str | None:
        """The short name."""
    @property
    def public_code(self) -> str | None:
        """The code passengers know."""

@final
class Elements(Generic[_E]):
    """An iterator over the objects of a delivery."""

    def __iter__(self) -> Self: ...
    def __next__(self) -> _E: ...

@overload
def read(
    path: str | PathLike[str], only: type[_E] | Sequence[type[_E]], *, threads: int = 0
) -> Elements[_E]: ...
@overload
def read(
    path: str | PathLike[str],
    only: str | Sequence[str | type[Element]] | None = None,
    *,
    threads: int = 0,
) -> Elements[Element]:
    """Read an XML document, a folder including subfolders, or a zip archive, object by object.

    ``only`` is a class such as ``netex.Line``, the name of an element, or a list of these. Only
    matching elements are returned, at any depth, which is much faster. Without it, every object
    is returned, and each frame after its objects.

    Elements are instances of their class, or of ``netex.Element`` if there is none. Documents are
    ordered by name, whatever the number of ``threads``; 0 means one thread per core.

    Raises ``OSError`` if the delivery cannot be opened, and ``UnreadableError`` if a document
    cannot be read to the end. Iteration can then continue with the next document.
    """

def main(arguments: Sequence[str]) -> int: ...
