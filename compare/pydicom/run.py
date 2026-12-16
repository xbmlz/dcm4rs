#!/usr/bin/env python3
"""Benchmark pydicom on one input file.

Usage: run.py <file> [iterations]

Prints one JSON object with the parse, element-access and write timings in milliseconds,
warmed up once and then measured `iterations` times. The layout matches the dcm4rs runner so
`compare/run.py` can put them side by side.
"""

import json
import statistics
import sys
import time
from pathlib import Path

import pydicom

ITERATIONS = int(sys.argv[2]) if len(sys.argv) > 2 else 10
PARSE = pydicom.dcmread


def measure(iterations, body):
    body()  # warm up
    runs = []
    for _ in range(iterations):
        start = time.perf_counter()
        body()
        runs.append((time.perf_counter() - start) * 1000.0)
    return runs


def operation(runs):
    ordered = sorted(runs)
    return {
        "median_ms": round(statistics.median(runs), 4),
        "p95_ms": round(ordered[min(int(len(runs) * 95 / 100), len(runs) - 1)], 4),
        "runs": [round(run, 4) for run in runs],
    }


def main():
    path = Path(sys.argv[1])
    case = path.stem

    parse = measure(ITERATIONS, lambda: PARSE(path))

    dataset = PARSE(path)

    def access():
        # The same elements the dcm4rs runner reads.
        _ = dataset.PatientName
        _ = dataset.StudyDate
        _ = dataset.Rows
        _ = dataset.Columns
        _ = dataset.SeriesInstanceUID

    access_runs = measure(ITERATIONS, access)

    output = str(path.with_suffix(".out"))

    def write():
        # Every implementation saves to a file, so the comparison includes the same I/O.
        dataset.save_as(output, enforce_file_format=True)

    write_runs = measure(ITERATIONS, write)

    def walk(dataset):
        total = 0
        for element in dataset:
            if element.VR == "SQ":
                for item in element.value:
                    total += 1 + walk(item)
        return total

    walk_runs = measure(ITERATIONS, lambda: walk(dataset))

    print(
        json.dumps(
            {
                "runner": "pydicom",
                "version": pydicom.__version__,
                "case": case,
                "operations": {
                    "parse": operation(parse),
                    "access": operation(access_runs),
                    "walk": operation(walk_runs),
                    "write": operation(write_runs),
                },
            }
        )
    )


if __name__ == "__main__":
    main()
