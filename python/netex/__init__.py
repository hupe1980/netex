"""Read and check NeTEx (CEN/TS 16614) deliveries.

>>> import netex
>>> netex.check("delivery.zip").accepted  # doctest: +SKIP
True
>>> for line in netex.read("delivery.zip", netex.Line):  # doctest: +SKIP
...     print(line.public_code, line.name)
"""

from ._native import (
    AvailabilityCondition,
    Calendar,
    DayType,
    DayTypeAssignment,
    DestinationDisplay,
    Element,
    Finding,
    Line,
    Location,
    NetexError,
    OperatingPeriod,
    Operator,
    PassengerStopAssignment,
    Quay,
    Report,
    Rule,
    RuleReport,
    ScheduledStopPoint,
    ServiceJourney,
    ServiceJourneyPattern,
    StopPlace,
    StopPointInJourneyPattern,
    StopTime,
    UnreadableError,
    __version__,
    check,
    read,
    rules,
)

RULES: dict[str, Rule] = {rule.name: rule for rule in rules}
"""Every rule by its name."""

__all__ = [
    "RULES",
    "AvailabilityCondition",
    "Calendar",
    "DayType",
    "DayTypeAssignment",
    "DestinationDisplay",
    "Element",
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
    "read",
]
