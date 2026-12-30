#!/usr/bin/env python3
"""Turns the JUnit XML that nextest writes into a Markdown report.

Usage: rust-test-report.py [--annotations] <junit.xml>

With --annotations, it prints GitHub workflow commands instead, which show each failed test on
the line of code where it panicked.
"""

import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

# CI passes the report between jobs in an environment variable, which Linux limits to 128 KiB.
MAX_BYTES = 100_000
MAX_FAILURES = 15
MAX_OUTPUT = 2_000
# GitHub shows this many errors, and as many warnings, per step.
MAX_ANNOTATIONS = 10
ANSI = re.compile(r"\x1b\[[0-9;]*m")


def failure_of(case):
    failure = case.find("failure")
    return case.find("error") if failure is None else failure


def flaky_failure_of(case):
    """The failure of a test that passed on a retry."""
    failure = case.find("flakyFailure")
    return case.find("flakyError") if failure is None else failure


def reason_of(failure):
    return ANSI.sub("", failure.text or failure.get("message") or "").strip()


def output_block(case, failure):
    # The reason comes first, so that long output cannot push it past the limit. It is usually an
    # excerpt of stderr, but not when a signal or a timeout ended the test.
    reason = reason_of(failure)
    stdout = ANSI.sub("", case.findtext("system-out") or "")
    stderr = ANSI.sub("", case.findtext("system-err") or "").replace(reason, "")
    text = "\n\n".join(part.strip() for part in (reason, stderr, stdout) if part.strip())
    if len(text) > MAX_OUTPUT:
        text = text[:MAX_OUTPUT] + "\n…(省略。全文は実行ログにある)"
    # The fence must be longer than any run of backticks in the output.
    fence = "`" * max([3] + [len(run) + 1 for run in re.findall(r"`+", text)])
    return f"{fence}text\n{text}\n{fence}"


def report(junit):
    if not junit.exists():
        return "# Rustのテスト\n\n❌ テストは、結果を出す前に失敗した。原因は実行ログにある。\n"

    root = ET.parse(junit).getroot()
    rows, failures, flaky = [], [], 0
    for case in root.iter("testcase"):
        failure = failure_of(case)
        name = case.get("name")
        mark = "✅" if failure is None else "❌"
        if failure is None and flaky_failure_of(case) is not None:
            mark = "⚠️"
            flaky += 1
        rows.append(f"| {mark} | `{name}` | {float(case.get('time', 0)):.3f}秒 |")
        if failure is not None:
            failures.append((name, output_block(case, failure)))

    total, seconds = len(rows), float(root.get("time", 0))
    if failures:
        summary = f"❌ {total}件中{len(failures)}件が失敗した({seconds:.3f}秒)。"
    else:
        summary = f"✅ {total}件すべてが成功した({seconds:.3f}秒)。"
    if flaky:
        summary += f"\n\n⚠️ {flaky}件は、失敗した後の再試行で成功した。"
    text = f"# Rustのテスト\n\n{summary}\n"

    if failures:
        text += "\n## 失敗したテスト\n"
        for name, block in failures[:MAX_FAILURES]:
            text += f"\n### `{name}`\n\n{block}\n"
        if len(failures) > MAX_FAILURES:
            text += f"\n残りの{len(failures) - MAX_FAILURES}件の出力は、実行ログにある。\n"

    table = "\n## すべてのテスト\n\n| 結果 | テスト | 時間 |\n| --- | --- | ---: |\n" + "\n".join(rows) + "\n"
    if len((text + table).encode()) > MAX_BYTES:
        table = "\n件数が多いため、すべてのテストの一覧は省いた。実行ログにある。\n"
    return text + table


def escape(value):
    return value.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")


def annotations(junit):
    if not junit.exists():
        return ""

    lines = []
    for case in ET.parse(junit).getroot().iter("testcase"):
        failure, level, title = failure_of(case), "error", "失敗したテスト"
        if failure is None:
            failure, level, title = flaky_failure_of(case), "warning", "再試行で成功したテスト"
        if failure is None:
            continue
        reason = reason_of(failure)
        properties = "title=" + escape(f"{title} {case.get('name')}").replace(":", "%3A").replace(",", "%2C")
        # A panic in a dependency has a path outside the repository, which GitHub cannot show.
        place = re.search(r"panicked at ([^\s:]+\.rs):(\d+):(\d+)", reason)
        if place and not place[1].startswith("/") and Path(place[1]).is_file():
            properties = f"file={place[1]},line={place[2]},col={place[3]},{properties}"
        lines.append(f"::{level} {properties}::{escape(reason[:MAX_OUTPUT])}\n")
    errors = [line for line in lines if line.startswith("::error")]
    warnings = [line for line in lines if line.startswith("::warning")]
    return "".join(errors[:MAX_ANNOTATIONS] + warnings[:MAX_ANNOTATIONS])


if __name__ == "__main__":
    convert = annotations if sys.argv[1] == "--annotations" else report
    sys.stdout.write(convert(Path(sys.argv[-1])))
