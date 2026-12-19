set pagination off
set confirm off
set debuginfod enabled off
set startup-with-shell off
unset environment
set environment PATH=/usr/libexec/perf-core:/usr/bin:/bin
set environment XSH_PREPARED_CACHE=off
set environment DEBUGINFOD_URLS=
set environment PREFIX=/usr
set environment PERF_BUILDID_DIR=.debug
starti
python
import gdb, collections
C = collections.defaultdict(collections.Counter)
class B(gdb.Breakpoint):
    def stop(self):
        f = gdb.newest_frame()
        sp = int(f.read_register("rsp")) & 0xffffffffffffffff
        n = int(f.read_register("rdx")) & 0xffffffffffffffff
        ra = int.from_bytes(bytes(gdb.selected_inferior().read_memory(sp, 8)), "little")
        C[ra][n] += 1
        return False
B("*0x7ffff5eea4e0")
def done(e):
    print("TOTAL", sum(sum(c.values()) for c in C.values()), "sites", len(C), "single-size-calls", sum(sum(c.values()) for c in C.values() if len(c) == 1))
    for ra, c in sorted(C.items(), key=lambda kv: -sum(kv[1].values()))[:10]:
        print("SITE", hex(ra - 0x7ffff5c00000), sum(c.values()), "distinct", len(c), "top", c.most_common(4))
gdb.events.exited.connect(done)
end
continue
