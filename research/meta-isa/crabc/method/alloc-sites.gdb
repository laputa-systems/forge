set pagination off
set confirm off
set startup-with-shell off
set debuginfod enabled off
unset environment
set environment PATH=/usr/libexec/perf-core:/usr/bin:/bin
set environment XSH_PREPARED_CACHE=off
set environment DEBUGINFOD_URLS=
set environment PREFIX=/usr
set environment PERF_BUILDID_DIR=.debug
starti
python
import gdb, os, collections

BASE = 0x7ffff5c00000
CFG = {}
for item in os.environ.get('MEASURE_SYMS', '').split(','):
    if not item:
        continue
    k, v = item.split('=', 1)
    CFG[k] = int(v, 0)

OUT = os.environ.get('SITE_OUT', '')
SAMPLE = int(os.environ.get('SITE_SAMPLE', '128'))
FRAMES = int(os.environ.get('SITE_FRAMES', '12'))

# kind -> (config key, size register)
KEYS = [
    ('mi_malloc', 'rdi'),
    ('mi_zalloc', 'rdi'),
    ('mi_malloc_aligned', 'rdi'),
    ('mi_zalloc_aligned', 'rdi'),
    ('mi_realloc', 'rsi'),
    ('mi_realloc_aligned', 'rsi'),
]

COUNT = collections.defaultdict(int)
BYTES = collections.defaultdict(int)
SIZES = collections.defaultdict(collections.Counter)
SEEN = collections.defaultdict(int)
BTS = []

inferior = None

def reg(name):
    return int(gdb.selected_frame().read_register(name)) & ((1 << 64) - 1)

def read_u64(addr):
    return int.from_bytes(bytes(inferior.read_memory(addr, 8)), 'little')

class AllocBP(gdb.Breakpoint):
    def __init__(self, spec, kind, size_reg):
        super().__init__(spec, internal=True)
        self.kind = kind
        self.size_reg = size_reg
    def stop(self):
        try:
            sp = reg('rsp')
            ra = read_u64(sp)
            site = (ra - BASE) & ((1 << 64) - 1)
            size = reg(self.size_reg)
            key = (self.kind, site)
            COUNT[key] += 1
            BYTES[key] += size
            SIZES[key][size] += 1
            n = SEEN[key]
            SEEN[key] = n + 1
            if n < 3 or (SAMPLE > 0 and n % SAMPLE == 0):
                frames = []
                try:
                    f = gdb.newest_frame()
                    while f is not None and len(frames) < FRAMES:
                        frames.append((f.pc() - BASE) & ((1 << 64) - 1))
                        f = f.older()
                except Exception:
                    frames.append(0xffffffffffffffff)
                BTS.append((self.kind, site, n, size, frames))
        except Exception:
            pass
        return False

def install():
    for kind, size_reg in KEYS:
        addr = CFG.get(kind)
        if addr:
            AllocBP('*0x%x' % addr, kind, size_reg)

def done(e):
    lines = []
    for (kind, site), count in sorted(COUNT.items(), key=lambda kv: -kv[1]):
        lines.append("SITE\t%s\t%x\t%d\t%d" % (kind, site, count, BYTES[(kind, site)]))
        for size, n in SIZES[(kind, site)].most_common(12):
            lines.append("SZ\t%s\t%x\t%d\t%d" % (kind, site, size, n))
    for kind, site, n, size, frames in BTS:
        lines.append("BT\t%s\t%x\t%d\t%d\t%s" % (kind, site, n, size, ' '.join('%x' % x for x in frames)))
    if OUT:
        open(OUT, 'w').write('\n'.join(lines) + '\n')
    print("SITES_DONE sites=%d bts=%d" % (len(COUNT), len(BTS)))

gdb.events.exited.connect(done)
inferior = gdb.selected_inferior()
install()
end
continue
quit
