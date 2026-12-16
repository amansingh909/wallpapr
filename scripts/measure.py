#!/usr/bin/env python3
"""CPU, memory and GPU use of running processes, read from /proc.

    measure.py SECONDS COMM [COMM...]

Prints one line: the processes' CPU time as a percent of one core, their
resident memory, and how busy each GPU driver was for them (from the DRM
fdinfo engine counters).
"""
import os
import re
import sys
import time


def pids(comms):
    out = []
    for p in os.listdir("/proc"):
        if not p.isdigit():
            continue
        try:
            with open(f"/proc/{p}/comm") as f:
                if f.read().strip() in comms:
                    out.append(int(p))
        except OSError:
            pass
    return out


def cpu_ticks(p):
    try:
        with open(f"/proc/{p}/stat") as f:
            fields = f.read().rsplit(")", 1)[1].split()
        return int(fields[11]) + int(fields[12])
    except OSError:
        return 0


def rss_kb(p):
    try:
        with open(f"/proc/{p}/status") as f:
            for line in f:
                if line.startswith("VmRSS"):
                    return int(line.split()[1])
    except OSError:
        pass
    return 0


def gpu_ns(p):
    total, seen = {}, set()
    try:
        fds = os.listdir(f"/proc/{p}/fdinfo")
    except OSError:
        return total
    for fd in fds:
        try:
            with open(f"/proc/{p}/fdinfo/{fd}") as f:
                txt = f.read()
        except OSError:
            continue
        m = re.search(r"drm-driver:\s*(\S+)", txt)
        if not m:
            continue
        cid = re.search(r"drm-client-id:\s*(\d+)", txt)
        key = (m.group(1), cid.group(1) if cid else fd)
        if key in seen:
            continue
        seen.add(key)
        ns = sum(int(x) for x in re.findall(r"drm-engine-[a-z-]+:\s*(\d+) ns", txt))
        total[m.group(1)] = total.get(m.group(1), 0) + ns
    return total


def snapshot(ps):
    cpu = sum(cpu_ticks(p) for p in ps)
    gpu = {}
    for p in ps:
        for k, v in gpu_ns(p).items():
            gpu[k] = gpu.get(k, 0) + v
    return cpu, gpu


def main():
    secs = float(sys.argv[1])
    comms = set(sys.argv[2:])
    ps = pids(comms)
    if not ps:
        print("no process named", " ".join(sorted(comms)))
        return 1
    tck = os.sysconf("SC_CLK_TCK")
    c0, g0 = snapshot(ps)
    t0 = time.time()
    time.sleep(secs)
    dt = time.time() - t0
    ps = pids(comms)
    c1, g1 = snapshot(ps)
    rss = sum(rss_kb(p) for p in ps)
    gpus = ", ".join(
        f"{k} {100 * (g1[k] - g0.get(k, 0)) / (dt * 1e9):.1f}%" for k in sorted(g1)
    ) or "no per-process GPU stats"
    print(
        f"cpu {100 * (c1 - c0) / tck / dt:.1f}% of one core, rss {rss / 1024:.0f} MB, "
        f"gpu busy: {gpus} ({len(ps)} processes, {dt:.0f} s)"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
