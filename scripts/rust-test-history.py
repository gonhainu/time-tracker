#!/usr/bin/env python3
"""Records the results of the Rust tests over time, and reports how they change.

Usage:
  rust-test-history.py record <junit.xml>           prints this run as one line of JSON
  rust-test-history.py report <history> <run.json>  prints the trends as Markdown

<history> is a checkout of the `test-history` branch, whose rust/*.jsonl files have one line per
run. <run.json> is the output of `record`, which the branch does not have yet.
"""

import json
import os
import sys
import xml.etree.ElementTree as ET
from collections import defaultdict
from datetime import datetime, timezone
from pathlib import Path
from statistics import median

# Times are compared only between runs on main, which test one line of commits.
MAIN_RUNS = 30
RECENT_RUNS = 5
MIN_RUNS = 10
# Differences below these are noise.
SLOWER_RATIO = 1.5
SLOWER_SECONDS = 0.05

UNSTABLE_RUNS = 200
MAX_ROWS = 10


def result_of(case):
    if case.find("failure") is not None or case.find("error") is not None:
        return "fail"
    if case.find("flakyFailure") is not None or case.find("flakyError") is not None:
        return "flaky"
    return "pass"


def record(junit):
    root = ET.parse(junit).getroot()
    env = os.environ
    return {
        "time": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "commit": env["COMMIT"],
        "branch": env["BRANCH"],
        "pull_request": int(env["PULL_REQUEST"]) if env.get("PULL_REQUEST") else None,
        "run": int(env["GITHUB_RUN_ID"]),
        "attempt": int(env["GITHUB_RUN_ATTEMPT"]),
        "seconds": float(root.get("time", 0)),
        "tests": [
            {
                "binary": case.get("classname"),
                "name": case.get("name"),
                "result": result_of(case),
                "seconds": float(case.get("time", 0)),
            }
            for case in root.iter("testcase")
        ],
    }


def key_of(test):
    """Tests in different binaries can have the same name."""
    return test["name"], test.get("binary") or ""


def is_main(run):
    return run["pull_request"] is None and run["branch"] == "main"


def times(runs):
    seconds = defaultdict(list)
    for run in runs:
        for test in run["tests"]:
            # The time of a failed test says little about its speed.
            if test["result"] != "fail":
                seconds[key_of(test)].append(test["seconds"])
    return seconds


def time_section(runs):
    runs = [run for run in runs if is_main(run)][-MAIN_RUNS:]
    text = "\n## 時間の推移(main)\n\n"
    if len(runs) < 2:
        return text + f"mainの記録は{len(runs)}回分である。2回分から図を表示する。\n"

    values = ", ".join(f"{run['seconds']:.3f}" for run in runs)
    top = max(run["seconds"] for run in runs)
    text += (
        # The default line is almost invisible on white.
        '```mermaid\n%%{init: {"themeVariables": {"xyChart": {"plotColorPalette": "#3b82f6"}}}}%%\n'
        "xychart-beta\n"
        f'    title "全テストの実行時間(直近{len(runs)}回)"\n'
        f'    x-axis "古い順" 1 --> {len(runs)}\n'
        # Without a range, tiny differences would fill the height of the chart.
        f'    y-axis "秒" 0 --> {max(top * 1.2, 0.001):.3f}\n'
        f"    line [{values}]\n```\n\n"
    )
    if len(runs) < MIN_RUNS:
        return text + f"遅くなったテストは、mainの記録が{MIN_RUNS}回分になると表示する(現在{len(runs)}回分)。\n"

    before, after = times(runs[:-RECENT_RUNS]), times(runs[-RECENT_RUNS:])
    slower = []
    for key in before.keys() & after.keys():
        old, new = median(before[key]), median(after[key])
        if new >= old * SLOWER_RATIO and new - old >= SLOWER_SECONDS:
            slower.append((new - old, key, old, new))
    if not slower:
        return text + f"直近{RECENT_RUNS}回で、それ以前より遅くなったテストはない。\n"
    text += f"直近{RECENT_RUNS}回の中央値が、それ以前より大きく増えたテスト:\n\n"
    text += "| テスト | 以前 | 直近 |\n| --- | ---: | ---: |\n"
    for _, (name, _), old, new in sorted(slower, reverse=True)[:MAX_ROWS]:
        text += f"| `{name}` | {old:.3f}秒 | {new:.3f}秒 |\n"
    return text


def unstable_section(runs):
    runs = runs[-UNSTABLE_RUNS:]
    count, failed, flaky = defaultdict(int), defaultdict(int), defaultdict(int)
    # A test is also unstable when "Re-run jobs" changes its result. Separate runs of one commit do
    # not count, because a pull request is tested merged into main, which can have changed.
    results = defaultdict(set)
    for run in runs:
        for test in run["tests"]:
            key = key_of(test)
            count[key] += 1
            failed[key] += test["result"] == "fail"
            flaky[key] += test["result"] == "flaky"
            results[key, run["run"]].add(test["result"] == "fail")
    changed = defaultdict(int)
    for (key, _), outcomes in results.items():
        changed[key] += len(outcomes) > 1

    text = f"\n## 不安定なテスト(PRを含む直近{len(runs)}回)\n\n"
    unstable = [key for key in count if flaky[key] or changed[key]]
    if not unstable:
        return text + "同じコードで結果が変わったテストはない。\n"
    text += "| テスト | 再試行で成功 | 再実行で変化 | 失敗 | 実行 |\n| --- | ---: | ---: | ---: | ---: |\n"
    unstable.sort(key=lambda key: (-(flaky[key] + changed[key]) / count[key], key))
    for key in unstable[:MAX_ROWS]:
        text += f"| `{key[0]}` | {flaky[key]} | {changed[key]} | {failed[key]} | {count[key]} |\n"
    return text


def report(history, current):
    runs = [
        json.loads(line)
        for path in history.glob("rust/*.jsonl")
        for line in path.read_text().splitlines()
        if line
    ]
    runs.append(json.loads(current.read_text()))
    runs.sort(key=lambda run: run["time"])
    return "# Rustのテストの推移\n" + time_section(runs) + unstable_section(runs)


if __name__ == "__main__":
    command, *paths = sys.argv[1:]
    if command == "record":
        print(json.dumps(record(Path(paths[0])), ensure_ascii=False, separators=(",", ":")))
    else:
        sys.stdout.write(report(*map(Path, paths)))
