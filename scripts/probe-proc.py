"""Measure /proc costs that shape the collector: maps read time, change rate, encoded size, smaps cost.

Run with python3 -I; unprivileged it sees only readable processes and reports the rest as denied.
"""
import os, time, hashlib, sys

def varint(n):
    size = 1
    while n >= 0x80:
        n >>= 7; size += 1
    return size

def read(path):
    with open(path, 'rb') as f:
        return f.read()

def one_pass():
    t0 = time.perf_counter()
    procs = {}
    denied = gone = kthreads = 0
    maps_time = 0.0
    for name in os.listdir('/proc'):
        if not name.isdigit():
            continue
        pid = int(name)
        try:
            stat = read(f'/proc/{pid}/stat')
            start = int(stat[stat.rindex(b')') + 2:].split()[19])
            m0 = time.perf_counter()
            maps = read(f'/proc/{pid}/maps')
            maps_time += time.perf_counter() - m0
        except PermissionError:
            denied += 1; continue
        except (FileNotFoundError, ProcessLookupError):
            gone += 1; continue
        if not maps:
            kthreads += 1
        procs[(pid, start)] = maps
    return procs, time.perf_counter() - t0, maps_time, denied, gone, kthreads

def analyse(procs):
    regions = 0; raw = 0; paths = {}; enc = 0; per_proc = []
    for maps in procs.values():
        raw += len(maps)
        prev_end = 0; n = 0
        for line in maps.splitlines():
            parts = line.split(None, 5)
            lo, hi = (int(x, 16) for x in parts[0].split(b'-'))
            off = int(parts[2], 16)
            major, minor = (int(x, 16) for x in parts[3].split(b':'))
            inode = int(parts[4])
            path = parts[5].strip() if len(parts) > 5 else b''
            pid_ = paths.setdefault(path, len(paths))
            enc += varint(lo - prev_end) + varint(hi - lo) + 1 + varint(off) + varint(major << 20 | minor) + varint(inode) + varint(pid_)
            prev_end = hi; n += 1
        regions += n; per_proc.append(n)
    table = sum(len(p) + varint(len(p)) for p in paths)
    return regions, raw, len(paths), enc, table, sorted(per_proc)

p1, wall1, mt1, denied, gone, kth = one_pass()
time.sleep(1.0)
p2, wall2, mt2, _, _, _ = one_pass()
regions, raw, npaths, enc, table, per = analyse(p2)
h1 = {k: hashlib.blake2b(v, digest_size=8).digest() for k, v in p1.items()}
common = [k for k in p2 if k in h1]
changed = sum(1 for k in common if hashlib.blake2b(p2[k], digest_size=8).digest() != h1[k])
total_pids = sum(1 for n in os.listdir('/proc') if n.isdigit())
print(f"pids in /proc: {total_pids}; readable: {len(p2)} (kernel threads with empty maps: {kth}); denied: {denied}; vanished: {gone}")
print(f"pass wall time: {wall1*1000:.0f} ms, {wall2*1000:.0f} ms (maps reads alone: {mt1*1000:.0f}, {mt2*1000:.0f} ms)")
print(f"regions: {regions}; per process median {per[len(per)//2]}, p90 {per[int(len(per)*.9)]}, max {per[-1]}")
print(f"raw maps text: {raw/1e6:.1f} MB; distinct paths: {npaths}")
print(f"binary estimate: regions {enc/1e6:.2f} MB + path table {table/1e3:.0f} kB")
print(f"maps changed in 1 s: {changed} of {len(common)} surviving processes; new {len(set(p2)-set(p1))}, gone {len(set(p1)-set(p2))}")
big = max(p2, key=lambda k: p2[k].count(b'\n'))
t0 = time.perf_counter()
try:
    s = read(f'/proc/{big[0]}/smaps'); t = time.perf_counter() - t0
    t0 = time.perf_counter(); read(f'/proc/{big[0]}/smaps_rollup'); tr = time.perf_counter() - t0
    print(f"smaps of pid {big[0]} ({p2[big].count(b'\n')} regions): {t*1000:.1f} ms, {len(s)/1e6:.2f} MB; smaps_rollup {tr*1000:.1f} ms")
except OSError as e:
    print("smaps:", e)
