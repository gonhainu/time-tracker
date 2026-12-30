#!/usr/bin/env python3
"""Turns the JUnit XML that nextest writes into a Markdown report.

Usage: rust-test-report.py <junit.xml>
"""

import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

# CI passes the report between jobs in an environment variable, which Linux limits to 128 KiB.
MAX_BYTES = 100_000
MAX_FAILURES = 15
MAX_OUTPUT = 2_000


def output_block(case, failure):
    # The reason comes first, so that long output cannot push it past the limit. It is usually an
    # excerpt of stderr, but not when a signal or a timeout ended the test.
    reason = (failure.text or failure.get("message") or "").strip()
    stdout = case.findtext("system-out") or ""
    stderr = (case.findtext("system-err") or "").replace(reason, "")
    text = "\n\n".join(part.strip() for part in (reason, stderr, stdout) if part.strip())
    text = re.sub(r"\x1b\[[0-9;]*m", "", text)
    if len(text) > MAX_OUTPUT:
        text = text[:MAX_OUTPUT] + "\n…(省略。全文は実行ログにある)"
    # The fence must be longer than any run of backticks in the output.
    fence = "`" * max([3] + [len(run) + 1 for run in re.findall(r"`+", text)])
    return f"{fence}text\n{text}\n{fence}"


def report(junit):
    if not junit.exists():
        return "# Rustのテスト\n\n❌ テストは、結果を出す前に失敗した。原因は実行ログにある。\n"

    root = ET.parse(junit).getroot()
    rows, failures = [], []
    for case in root.iter("testcase"):
        failure = case.find("failure")
        if failure is None:
            failure = case.find("error")
        name = case.get("name")
        rows.append(f"| {'✅' if failure is None else '❌'} | `{name}` | {float(case.get('time', 0)):.3f}秒 |")
        if failure is not None:
            failures.append((name, output_block(case, failure)))

    total, seconds = len(rows), float(root.get("time", 0))
    if failures:
        summary = f"❌ {total}件中{len(failures)}件が失敗した({seconds:.3f}秒)。"
    else:
        summary = f"✅ {total}件すべてが成功した({seconds:.3f}秒)。"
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


if __name__ == "__main__":
    sys.stdout.write(report(Path(sys.argv[1])))
