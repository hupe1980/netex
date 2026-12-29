"""The package as installed: the same report as the command, as Python values."""

import json
import os
import signal
import subprocess
import sys
import threading
import time
from pathlib import Path

import pytest

import netex

DATA = Path(__file__).parents[2] / "tests" / "data"
NAMESPACE = "http://www.netex.org.uk/netex"


def test_a_good_delivery_is_accepted() -> None:
    report = netex.check(DATA / "good")
    assert report.accepted
    assert report.rules == report.findings == report.left_out == []
    assert (report.documents, report.objects, report.references) == (2, 20, 9)
    assert report.unchecked_references == 0
    assert str(report).startswith("Accepted: nothing found")
    assert repr(report) == "<Report accepted, 2 documents, 0 rules with findings>"


def test_findings_say_what_and_where() -> None:
    report = netex.check(str(DATA / "broken" / "line-1.xml"))
    assert not report.accepted
    finding = next(f for f in report.findings if f.rule == "ref-missing")
    assert (finding.severity, finding.allowed, finding.occurrences) == ("error", False, 1)
    assert (finding.document, finding.line, finding.column) == ("line-1.xml", 11, 11)
    assert finding.tag == '<OperatorRef ref="ex:Operator:1" version="1"/>'
    assert finding.message == "no object ex:Operator:1"
    assert finding.object == "Line ex:Line:1"


def test_every_rule_is_found_and_explained() -> None:
    report = netex.check(DATA / "broken")
    assert {rule.rule for rule in report.rules} == set(netex.RULES)
    for rule in report.rules:
        assert rule.title == netex.RULES[rule.rule].title
        assert rule.count == rule.occurrences == len(rule.findings) == 1
    assert "stop" in netex.RULES["ref-missing"].explanation
    assert netex.RULES["ref-missing"].source.startswith("NeTEx schema")


def test_json_is_the_report() -> None:
    report = netex.check(DATA / "broken")
    data = json.loads(report.to_json())
    assert [rule["rule"] for rule in data["rules"]] == [rule.rule for rule in report.rules]


def test_rules_are_allowed_and_denied() -> None:
    path = DATA / "broken" / "line-1.xml"
    rules = {rule.rule: rule for rule in netex.check(path).rules}
    errors = [name for name, rule in rules.items() if rule.severity == "error"]
    assert netex.check(path, allow=errors).accepted
    assert not netex.check(path, allow=errors, deny=["days-none"]).accepted
    count = rules["ref-missing"].count
    counted = netex.check(path, allow=[*errors, f"ref-missing={count}"])
    missing = next(rule for rule in counted.rules if rule.rule == "ref-missing")
    assert (counted.accepted, missing.allowed, missing.allowed_up_to) == (True, True, count)
    assert missing.elements["OperatorRef"] == 1
    assert not netex.check(path, allow=[*errors, f"ref-missing={count - 1}"]).accepted
    with pytest.raises(ValueError, match="is not a number of findings"):
        netex.check(path, allow=["ref-missing=some"])
    with pytest.raises(ValueError, match="did you mean ref-missing"):
        netex.check(path, allow=["ref-mising"])
    with pytest.raises(ValueError, match="cannot be allowed"):
        netex.check(path, allow=["unreadable"])
    with pytest.raises(TypeError):
        netex.check(path, allow="ref-missing")


def test_no_verdict_is_an_exception(tmp_path: Path) -> None:
    with pytest.raises(FileNotFoundError) as missing:
        netex.check(tmp_path / "missing.zip")
    assert missing.value.filename == str(tmp_path / "missing.zip")
    with pytest.raises(netex.NetexError, match="no NeTEx object"):
        netex.check(tmp_path)


@pytest.fixture(scope="session")
def large(tmp_path_factory: pytest.TempPathFactory) -> Path:
    """Long enough to do something meanwhile."""
    path = tmp_path_factory.mktemp("large") / "large.xml"
    line = "<Line id='x'/>\n" * 100_000
    with path.open("w") as file:
        file.write(f"<PublicationDelivery xmlns='{NAMESPACE}'>")
        for _ in range(40):
            file.write(line)
        file.write("</PublicationDelivery>")
    return path


def test_other_threads_run_meanwhile(large: Path) -> None:
    ticks = 0
    done = threading.Event()

    def tick() -> None:
        nonlocal ticks
        while not done.wait(0.005):
            ticks += 1

    thread = threading.Thread(target=tick)
    thread.start()
    netex.check(large)
    done.set()
    thread.join()
    assert ticks > 5


@pytest.mark.skipif(sys.platform == "win32", reason="no signals to send")
def test_ctrl_c_ends_a_check(large: Path) -> None:
    # A shell that starts the tests in the background has it ignored.
    before = signal.signal(signal.SIGINT, signal.default_int_handler)
    timer = threading.Timer(0.1, os.kill, (os.getpid(), signal.SIGINT))
    timer.start()
    started = time.monotonic()
    with pytest.raises(KeyboardInterrupt):
        for _ in range(100):
            netex.check(large)
    assert time.monotonic() - started < 5
    timer.join()
    signal.signal(signal.SIGINT, before)


def test_the_command_comes_along() -> None:
    def run(*arguments: object) -> subprocess.CompletedProcess[str]:
        command = [sys.executable, "-m", "netex", *map(str, arguments)]
        return subprocess.run(command, capture_output=True, text=True, encoding="utf-8")

    broken = run("check", DATA / "broken")
    assert broken.returncode == 1
    assert broken.stdout == str(netex.check(DATA / "broken"))
    assert run("check", DATA / "good").returncode == 0
    assert run("check", "missing.zip").returncode == 2
    assert run("--version").stdout == f"netex {netex.__version__}\n"
