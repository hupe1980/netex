"""Reading, as the built package gives it."""

import signal
import subprocess
import sys
import threading
import time
from datetime import date, timedelta
from pathlib import Path

import pytest

import netex

GOOD = Path(__file__).parents[2] / "tests/data/good"
HEAD = '<PublicationDelivery xmlns="http://www.netex.org.uk/netex">'


def write(path: Path, content: str) -> Path:
    path.write_text(f"{HEAD}{content}</PublicationDelivery>", encoding="utf-8")
    return path


def test_lines_have_their_values() -> None:
    lines = list(netex.read(GOOD, netex.Line))
    assert lines
    assert all(isinstance(line, netex.Line) and line.tag == "Line" for line in lines)
    assert lines[0].id
    assert isinstance(lines[0].operators, list)


def test_everything_comes_as_its_kind(tmp_path: Path) -> None:
    path = write(
        tmp_path / "a.xml",
        '<CompositeFrame id="c"><FrameDefaults><X>1</X></FrameDefaults><frames><SiteFrame id="s">'
        '<stopPlaces><StopPlace id="p"><Name>Süd &amp; Ost</Name><Centroid><Location><Longitude>8.5'
        "</Longitude><Latitude>47</Latitude></Location></Centroid><quays><Quay id='q'/></quays>"
        '</StopPlace></stopPlaces><notices><Notice id="n" x="y"><Text>t</Text></Notice></notices>'
        "</SiteFrame></frames></CompositeFrame>",
    )
    elements = list(netex.read(path))
    assert [element.tag for element in elements] == [
        "StopPlace",
        "Notice",
        "SiteFrame",
        "CompositeFrame",
        "PublicationDelivery",
    ]
    place, notice, *_ = elements
    assert isinstance(place, netex.StopPlace)
    assert (place.name, place.quays[0].id) == ("Süd & Ost", "q")
    assert place.location is not None
    assert (place.location.longitude, place.location.latitude) == (8.5, 47.0)
    assert type(notice) is netex.Element
    assert (notice.attributes, notice.value("Text")) == ({"id": "n", "x": "y"}, "t")
    assert str(notice) == '<Notice id="n" x="y"><Text>t</Text></Notice>'
    assert notice.frame is not None
    assert notice.frame.frame is not None
    assert notice.frame.frame.value("FrameDefaults/X") == "1"
    names = [element.tag for element in netex.read(path, ["Notice", netex.Quay])]
    assert names == ["Quay", "Notice"]


def test_times_and_dates_are_those_of_python(tmp_path: Path) -> None:
    path = write(
        tmp_path / "a.xml",
        '<TimetableFrame><vehicleJourneys><ServiceJourney id="j"><calls><Call>'
        '<ScheduledStopPointRef ref="s"/><Departure><Time>01:10:00</Time><DayOffset>1</DayOffset>'
        '</Departure></Call></calls></ServiceJourney><ServiceJourney id="k"><calls><Call><Arrival>'
        "<Time>x</Time></Arrival></Call></calls></ServiceJourney></vehicleJourneys></TimetableFrame><ServiceCalendarFrame>"
        '<operatingPeriods><UicOperatingPeriod id="u"><FromDate>2027-02-28</FromDate>'
        "<ToDate>2027-03-02</ToDate><ValidDayBits>101</ValidDayBits></UicOperatingPeriod></operatingPeriods>"
        "</ServiceCalendarFrame>",
    )
    good, bad = netex.read(path, netex.ServiceJourney)
    (stop,) = good.times
    assert (stop.stop_point, stop.arrival) == ("s", None)
    assert stop.departure == timedelta(days=1, hours=1, minutes=10)
    with pytest.raises(ValueError, match="ServiceJourney k"):
        _ = bad.times
    (period,) = netex.read(path, netex.OperatingPeriod)
    assert period.dates == [date(2027, 2, 28), date(2027, 3, 2)]
    assert period.to_date == date(2027, 3, 2)


def test_a_broken_document_raises_and_the_next_one_goes_on(tmp_path: Path) -> None:
    write(tmp_path / "2.xml", '<ServiceFrame><lines><Line id="2"/></lines></ServiceFrame>')
    (tmp_path / "1.xml").write_text(f'{HEAD}<ServiceFrame>\n<lines><Line id="1"/>')
    lines = netex.read(tmp_path, netex.Line)
    assert next(lines).id == "1"
    with pytest.raises(netex.UnreadableError) as raised:
        next(lines)
    assert (raised.value.document, raised.value.line) == ("1.xml", 2)
    assert [line.id for line in lines] == ["2"]


def test_wrong_arguments(tmp_path: Path) -> None:
    with pytest.raises(FileNotFoundError):
        netex.read(tmp_path / "nothing")
    with pytest.raises(TypeError, match=r"netex\.Line"):
        netex.read(GOOD, int)  # type: ignore[type-var]


@pytest.fixture(scope="module")
def large(tmp_path_factory: pytest.TempPathFactory) -> Path:
    lines = '<Line id="1"><Name>a name</Name></Line>' * 1_500_000
    path = tmp_path_factory.mktemp("large") / "large.xml"
    return write(path, f"<ServiceFrame><lines>{lines}</lines></ServiceFrame>")


def test_other_threads_go_on(large: Path) -> None:
    ticks = 0
    done = threading.Event()

    def tick() -> None:
        nonlocal ticks
        while not done.wait(0.001):
            ticks += 1

    thread = threading.Thread(target=tick)
    thread.start()
    assert list(netex.read(large, "Nothing")) == []
    done.set()
    thread.join()
    assert ticks > 10


@pytest.mark.skipif(sys.platform == "win32", reason="signals")
def test_an_interrupt_ends_a_long_wait(large: Path) -> None:
    code = (
        # A shell that runs this in the background would have the signal ignored.
        "import signal, sys, netex\nsignal.signal(signal.SIGINT, signal.default_int_handler)\n"
        "print('go', flush=True)\n"
        "while True: list(netex.read(sys.argv[1], 'Nothing'))"
    )
    with subprocess.Popen(
        [sys.executable, "-c", code, str(large)],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    ) as process:
        assert process.stdout is not None
        assert process.stdout.readline() == "go\n"
        time.sleep(0.1)
        start = time.monotonic()
        process.send_signal(signal.SIGINT)
        try:
            _, error = process.communicate(timeout=20)
        finally:
            process.kill()
    assert time.monotonic() - start < 1.5
    assert "KeyboardInterrupt" in error


def test_a_calendar_knows_the_days_of_journeys(tmp_path: Path) -> None:
    path = write(
        tmp_path / "a.xml",
        '<ServiceCalendarFrame><all><DayType id="d"/><DayType id="none"/><DayTypeAssignment>'
        '<OperatingPeriodRef ref="p"/><DayTypeRef ref="d"/></DayTypeAssignment>'
        '<UicOperatingPeriod id="p"><FromDate>2027-01-11</FromDate><ToDate>2027-01-13</ToDate>'
        "<ValidDayBits>101</ValidDayBits></UicOperatingPeriod></all></ServiceCalendarFrame>"
        '<TimetableFrame><vehicleJourneys><ServiceJourney id="a"><dayTypes><DayTypeRef ref="d"/>'
        '</dayTypes></ServiceJourney><ServiceJourney id="b"><dayTypes><DayTypeRef ref="none"/>'
        "</dayTypes></ServiceJourney></vehicleJourneys></TimetableFrame>",
    )
    calendar = netex.Calendar(path)
    a, b = netex.read(path, netex.ServiceJourney)
    assert calendar.dates(a) == [date(2027, 1, 11), date(2027, 1, 13)]
    assert [calendar.runs(a, date(2027, 1, day)) for day in (11, 12)] == [True, False]
    with pytest.raises(ValueError, match="DayType none has no days assigned"):
        calendar.dates(b)
    with pytest.raises(FileNotFoundError):
        netex.Calendar(tmp_path / "missing.zip")
