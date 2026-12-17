"""Reads loadtest lines (key=value ...) on stdin and prints the median of each metric."""
import statistics
import sys

rows = [dict(kv.split("=", 1) for kv in line.split()) for line in sys.stdin if line.strip()]
keys = ["ops_per_sec", "p50_us", "p99_us", "p99.9_us"]
med = {k: statistics.median(float(r[k]) for r in rows) for k in keys}
print("MEDIAN engine=%s runs=%d ops_per_sec=%.0f p50_us=%.3f p99_us=%.3f p99.9_us=%.3f"
      % (rows[0]["engine"], len(rows), *med.values()))
