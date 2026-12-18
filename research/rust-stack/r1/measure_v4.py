#!/usr/bin/env python3
"""Run one bounded command and sample its Linux process group, not the whole host."""
import argparse
import json
import os
from pathlib import Path
import resource
import signal
import subprocess
import sys
import threading
import time

def read_key_values(path):
    try:
        return {line.split(":", 1)[0]: line.split(":", 1)[1].strip()
                for line in Path(path).read_text().splitlines() if ":" in line}
    except OSError:
        return {}

def process_group_sample(group, pagesize):
    rss = 0
    tasks = 0
    biggest = None
    for item in Path("/proc").iterdir():
        if not item.name.isascii() or not item.name.isdecimal():
            continue
        try:
            raw = (item / "stat").read_text()
            comm = raw[raw.index("(") + 1:raw.rindex(")")]
            parts = raw[raw.rindex(")") + 2:].split()
            if int(parts[2]) != group:
                continue
            task_rss = max(0, int(parts[21])) * pagesize  # stat field 24
            tasks += 1
            rss += task_rss
            if biggest is None or task_rss > biggest["rss_bytes"]:
                biggest = {"comm": comm, "rss_bytes": task_rss}
        except (OSError, ValueError, IndexError):
            pass  # The task exited between enumerating and reading /proc.
    info = read_key_values("/proc/meminfo")
    available = info.get("MemAvailable")
    return rss, tasks, biggest, int(available.split()[0]) * 1024 if available else None

def measure(argv, cwd, logfile, deadline, period, env, cores=None):
    pagesize = os.sysconf("SC_PAGE_SIZE")
    stats = {"samples": 0, "peak_sampled_group_rss_bytes": 0, "peak_visible_processes": 0,
             "peak_sampled_process": None, "lowest_guest_memavailable_bytes": None,
             "period_seconds": period, "allowed_cpus_before": sorted(os.sched_getaffinity(0)),
             "pin_cpus": cores,
             "guest_load_before": os.getloadavg()}
    if cores is not None:
        os.sched_setaffinity(0, cores)
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    with open(logfile, "wb") as output:
        start = time.monotonic_ns()
        process = subprocess.Popen(argv, cwd=cwd, env=env, stdout=output, stderr=subprocess.STDOUT,
                                   start_new_session=True)
        finished = threading.Event()
        result = {}
        fired = threading.Event()
        def enforce_timeout():
            if process.poll() is not None:
                return
            fired.set()
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass

        timer = threading.Timer(max(0, deadline - (time.monotonic_ns() - start)/1e9), enforce_timeout)
        timer.daemon = True

        def wait():
            result["exit_code"] = process.wait()  # Blocking wait, no subprocess timeout polling.
            stop = time.monotonic_ns()
            timer.cancel()
            result["timeout"] = fired.is_set()
            result["command_end_monotonic_ns"] = stop
            result["command_start_monotonic_ns"] = start
            result["wall_ns"] = stop - start
            finished.set()

        waiter = threading.Thread(target=wait)
        timer.start()
        waiter.start()
        while not finished.is_set():
            rss, tasks, biggest, available = process_group_sample(process.pid, pagesize)
            if tasks:
                stats["samples"] += 1
                stats["peak_sampled_group_rss_bytes"] = max(stats["peak_sampled_group_rss_bytes"], rss)
                stats["peak_visible_processes"] = max(stats["peak_visible_processes"], tasks)
            if biggest and (not stats["peak_sampled_process"] or biggest["rss_bytes"] > stats["peak_sampled_process"]["rss_bytes"]):
                stats["peak_sampled_process"] = biggest
            if available is not None and (stats["lowest_guest_memavailable_bytes"] is None or available < stats["lowest_guest_memavailable_bytes"]):
                stats["lowest_guest_memavailable_bytes"] = available
            finished.wait(period)
        waiter.join()
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    result.update(stats)
    result.update({"user_cpu_s": after.ru_utime - before.ru_utime, "system_cpu_s": after.ru_stime - before.ru_stime,
                   "largest_waited_child_rss_kib": after.ru_maxrss,
                   "guest_load_after": os.getloadavg(), "end_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())})
    return result

if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--cwd", type=Path, required=True)
    parser.add_argument("--log", type=Path, required=True)
    parser.add_argument("--seconds", type=float, default=240)
    parser.add_argument("--interval", type=float, default=.1)
    parser.add_argument("--cores", type=int, nargs="+")
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    argv = args.command[1:] if args.command[:1] == ["--"] else args.command
    if not argv:
        parser.error("missing command")
    result = measure(argv, args.cwd, args.log, args.seconds, args.interval, os.environ.copy(), args.cores)
    print(json.dumps(result))
    sys.exit(0 if result["exit_code"] == 0 else 1)
