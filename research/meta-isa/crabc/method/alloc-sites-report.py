#!/usr/bin/env python3
"""Summarize allocation-site backtraces captured by alloc-sites.gdb.

Usage:
  alloc-sites-report.py SITES.tsv XSH-BINARY [--instructions N --alloc-share PCT]

SITES.tsv is the SITE_OUT file written by alloc-sites.gdb.  The XSH binary is
used with `nm -n` and `c++filt` to symbolize PIE-relative return addresses.
`--instructions` is the exact `perf stat -e instructions:u` count and
`--alloc-share` is the measured allocator percentage of total instructions
(e.g. 18.08 from r4-first-checkpoint).  When both are supplied, the last column
estimates each site's share of allocator + free instructions, assuming a
realloc costs four times a malloc/fresh allocation.  That estimate is a
ranking aid, not an exact hardware count.

The "life" column marks a site `one-time` when any frame is inside OnceLock /
registry / ApiSpec initialization (including lazy initialization first reached
from the evaluator), otherwise `repeated`.  Sites are grouped by the first
non-generic caller frame so that Vec/String growth shims do not hide the
allocating source function.
"""

import argparse
import bisect
import collections
import re
import subprocess
import sys

REALLOC_WEIGHT = 4.0

GENERIC_SUBSTR = (
    "::finish_grow",
    "do_reserve_and_handle",
    "::grow_one",
    "::grow_amortized",
    "::grow_exact",
    "spec_from_iter",
    "SpecFromIter",
    "alloc::raw_vec::",
    "<alloc::raw_vec::RawVec",
    "<alloc::string::String as core::fmt::Write>::write_str",
    "<alloc::string::String as core::fmt::Write>::write_fmt",
    "core::fmt::write",
    "alloc::fmt::format",
    "format_inner",
    "alloc::string::String::push_str",
    "alloc::string::String::reserve",
    "alloc::vec::Vec<T,A>::reserve",
    "alloc::vec::Vec<T,A>::extend",
    "alloc::vec::Vec<T,A>::push",
    "<alloc::vec::Vec<T,A> as core::iter::traits::collect::Extend",
    "alloc::vec::Vec<T,A>::with_capacity",
    "alloc::slice::",
    "alloc::alloc::",
    "core::alloc::",
    "<std::alloc::",
    "std::alloc::",
    "<alloc::boxed::Box<T,A>>::new_uninit",
)
FORGE_GENERIC_RE = re.compile(r"^forge\.(shared|param)\.\d+$")
HASH_SUFFIX_RE = re.compile(r"\[[0-9a-f]{16}\]")
ONE_TIME_SUBSTR = (
    "OnceLock",
    "call_once_force",
    "sync::once::futures",
    "from_canonical_registry",
    "build_api_spec",
    "EmbeddedModuleLoader",
    "load_stdlib_modules",
    "try_prepare_program",
    "prepare_program",
)
EVAL_SUBSTR = (
    "Evaluator",
    "ExplicitFrames",
    "eval_lowered",
    "eval_indexed",
    "lowered_run::",
)


def load_symbols(binary):
    out = subprocess.check_output(
        ["nm", "-n", "--defined-only", binary], text=True, errors="replace"
    )
    syms = []
    for line in out.splitlines():
        parts = line.split(None, 2)
        if len(parts) < 3:
            continue
        try:
            addr = int(parts[0], 16)
        except ValueError:
            continue
        if parts[1] not in "TtWw":
            continue
        syms.append((addr, parts[2]))
    syms.sort()
    return syms


class Symbols:
    def __init__(self, syms):
        self.syms = syms
        self.addrs = [addr for addr, _ in syms]
        self.demangled = {}

    def name(self, pc):
        idx = bisect.bisect_right(self.addrs, pc) - 1
        if idx < 0:
            return "<none>"
        addr, name = self.syms[idx]
        if pc - addr > 0x300000:
            return "<gap:%x>" % pc
        if name.startswith("_"):
            if name not in self.demangled:
                try:
                    self.demangled[name] = subprocess.check_output(
                        ["c++filt", name], text=True
                    ).strip()
                except Exception:
                    self.demangled[name] = name
            return self.demangled[name]
        return name


def normalize(name):
    return HASH_SUFFIX_RE.sub("", name)


def is_generic(name):
    if FORGE_GENERIC_RE.match(name):
        return True
    return any(part in name for part in GENERIC_SUBSTR)


def is_one_time(names):
    if any(part in name for name in names for part in ONE_TIME_SUBSTR):
        return True
    # Any allocation outside an evaluation stack is startup/prepare work.
    return not any(part in name for name in names for part in EVAL_SUBSTR)


def top_sites(tsv, binary, instructions, alloc_share):
    symbols = Symbols(load_symbols(binary))
    sites = collections.defaultdict(
        lambda: {
            "count": 0,
            "bytes": 0,
            "kinds": collections.Counter(),
            "sizes": collections.Counter(),
            "life": collections.Counter(),
            "paths": collections.Counter(),
        }
    )
    total = 0
    generic_only = 0
    total_weight = 0.0
    for line in open(tsv):
        fields = line.rstrip("\n").split("\t")
        if fields[0] != "BT":
            continue
        kind, site, n, size = fields[1], fields[2], int(fields[3]), int(fields[4])
        frames = [int(value, 16) for value in fields[5].split()]
        names = [normalize(symbols.name(pc)) for pc in frames]
        callers = names[1:]
        site_index = None
        for i, name in enumerate(callers):
            if not is_generic(name):
                site_index = i
                break
        if site_index is None:
            site_index = len(callers) - 1
            generic_only += 1
        key = callers[site_index]
        life = "one-time" if is_one_time(callers) else "repeated"
        data = sites[key]
        data["count"] += 1
        data["bytes"] += size
        data["kinds"][kind] += 1
        data["sizes"][size] += 1
        data["life"][life] += 1
        data["paths"][tuple(callers[site_index : site_index + 4])] += 1
        total += 1
        total_weight += REALLOC_WEIGHT if kind.startswith("mi_realloc") else 1.0

    allocator_instr_total = None
    if instructions is not None and alloc_share is not None:
        allocator_instr_total = instructions * alloc_share / 100.0

    rows = []
    for key, data in sites.items():
        weight = sum(
            count
            * (REALLOC_WEIGHT if kind.startswith("mi_realloc") else 1.0)
            for kind, count in data["kinds"].items()
        )
        estimate = (
            allocator_instr_total * weight / total_weight
            if allocator_instr_total is not None and total_weight
            else None
        )
        rows.append((key, data, estimate))

    one_time = sum(
        data["life"]["one-time"] for _, data, _ in rows
    )
    print(
        "TOTAL %d one_time %d (%.1f%%) repeated %d (%.1f%%) generic_only %d"
        % (
            total,
            one_time,
            100.0 * one_time / max(1, total),
            total - one_time,
            100.0 * (total - one_time) / max(1, total),
            generic_only,
        )
    )
    if allocator_instr_total is not None:
        print(
            "ESTIMATE allocator+free total %.0f instr (realloc weight %.1fx)"
            % (allocator_instr_total, REALLOC_WEIGHT)
        )
    print(
        "%-8s %-30s %8s %5s %6s %6s %12s %6s  %s"
        % (
            "life",
            "kinds",
            "count",
            "rep%",
            "alloc%",
            "bytes",
            "alloc_instr*",
            "bytes%",
            "site / top path",
        )
    )
    total_bytes = sum(data["bytes"] for _, data, _ in rows) or 1
    for key, data, estimate in sorted(rows, key=lambda row: -row[1]["count"])[:35]:
        kinds = ",".join(
            "%s:%d" % (kind, count) for kind, count in data["kinds"].most_common()
        )
        repeated = data["life"]["repeated"]
        life = "repeated" if repeated == data["count"] else (
            "one-time" if repeated == 0 else "mixed"
        )
        sizes = ", ".join(
            "%d:%d" % (size, count) for size, count in data["sizes"].most_common(4)
        )
        est = "-" if estimate is None else "%.0f" % estimate
        print(
            "%-8s %-30s %8d %4.1f%% %5.2f%% %6d %12s %5.1f%%  %s [%s]"
            % (
                life,
                kinds[:30],
                data["count"],
                100.0 * repeated / max(1, data["count"]),
                100.0 * data["count"] / max(1, total),
                data["bytes"],
                est,
                100.0 * data["bytes"] / total_bytes,
                key[:160],
                sizes,
            )
        )

    print("\nTOP SITES BY ESTIMATED ALLOCATOR INSTRUCTIONS:")
    for key, data, estimate in sorted(rows, key=lambda row: -(row[2] or -1))[:15]:
        est = "-" if estimate is None else "%.0f" % estimate
        print(
            "  %8d allocs (%6d repeated) %12s est instr  %s"
            % (
                data["count"],
                data["life"]["repeated"],
                est,
                key[:160],
            )
        )

    print("\nTOP PATHS:")
    for key, data, _ in sorted(rows, key=lambda row: -row[1]["count"])[:12]:
        print("\n## %d %s" % (data["count"], key))
        for path, count in data["paths"].most_common(3):
            print("  %6d  %s" % (count, " <- ".join(name[:110] for name in path)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tsv")
    parser.add_argument("binary")
    parser.add_argument("--instructions", type=float)
    parser.add_argument("--alloc-share", type=float)
    args = parser.parse_args()
    top_sites(args.tsv, args.binary, args.instructions, args.alloc_share)


if __name__ == "__main__":
    sys.exit(main())
