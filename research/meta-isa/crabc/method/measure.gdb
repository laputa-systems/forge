set pagination off
set confirm off
set startup-with-shell off
unset environment
set environment PATH=/usr/libexec/perf-core:/usr/bin:/bin
set environment XSH_PREPARED_CACHE=off
set environment DEBUGINFOD_URLS=
set environment PREFIX=/usr
set environment PERF_BUILDID_DIR=.debug
python
import gdb, os, struct, collections

BASE = 0x7ffff5c00000
CFG = {}
for item in os.environ.get('MEASURE_SYMS','').split(','):
    if not item: continue
    k,v = item.split('=',1)
    CFG[k] = int(v,0)

SLAB_CLASSES = 39
HUGE_CLASS = 42
SLICE = 65536
UNIT = 4096
BINS = [(0,0,'0'),(1,8,'1-8'),(9,16,'9-16'),(17,32,'17-32'),(33,64,'33-64'),
        (65,128,'65-128'),(129,256,'129-256'),(257,512,'257-512'),
        (513,1024,'513-1024'),(1025,2048,'1025-2048'),(2049,4096,'2049-4096'),
        (4097,8192,'4097-8192'),(8193,16384,'8193-16384'),
        (16385,65536,'16385-65536'),(65537,262144,'65537-262144'),
        (262145,524288,'262145-524288'),(524289,1<<62,'gt-524288')]

def bin_label(n):
    for lo,hi,lab in BINS:
        if lo <= n <= hi:
            return lab
    return 'gt-524288'

def R(n, fmt):
    return int.from_bytes(bytes(gdb.selected_inferior().read_memory(n, fmt[1])), 'little')

def reg(name):
    return int(gdb.selected_frame().read_register(name)) & ((1<<64)-1)

slabs = None
def init_slabs():
    global slabs
    if slabs is not None: return
    base = CFG['SLABS']
    vals = [R(base + i*8 + 4, ('u16',2)) for i in range(SLAB_CLASSES)]
    if any(s == 0 for s in vals):
        raise RuntimeError('bad slabs ' + repr(vals[:8]))
    slabs = vals

def good_class(size, align):
    if align <= 0 or (align & (align - 1)): align = 1
    ru = ((size - 1 if size > 0 else 0) | (align - 1)) + 1
    if ru > 524288 or align > 65536:
        return HUGE_CLASS, ((ru + UNIT - 1)//UNIT)*UNIT
    if ru <= 16384:
        for c,s in enumerate(slabs):
            if s >= ru:
                return c, s
        return SLAB_CLASSES, 16384
    if ru <= 65536 and align <= 4096:
        return SLAB_CLASSES, ((ru + 4095)//4096)*4096
    if ru <= 262144 and align <= 16384:
        return SLAB_CLASSES+1, ((ru + 16383)//16384)*16384
    return SLAB_CLASSES+2, ((ru + 65535)//65536)*65536

def u32_at(a):
    return R(a, ('u32',4))
def u8_at(a):
    return R(a, ('u8',1))
def u64_at(a):
    return R(a, ('u64',8))

def page_for(ptr):
    direct = CFG['DIRECT']
    idx = (ptr >> 16) & 0xffff
    rec = direct + idx*64
    if u8_at(rec + 24) != 0:
        return rec
    back = u8_at(rec + 26)
    if back == 0:
        return None
    rec2 = direct + ((idx - back) & 0xffff)*64
    if u8_at(rec2 + 24) != 0 and back < u8_at(rec2 + 26):
        return rec2
    return None

def block_size_at(ptr):
    if ptr == 0:
        return (None, 0, 'null')
    page = page_for(ptr)
    if page is None:
        return (None, 0, 'nopage')
    cls = u8_at(page + 25)
    if cls < SLAB_CLASSES:
        return (cls, slabs[cls], 'slab')
    if cls in (39,40,41):
        shift = 12 + 2*(cls - 39)
        bitmap = u64_at(page + 8)
        if bitmap == 0:
            return (cls, 0, 'run-nobitmap')
        start = u32_at(page + 16) * 65536
        off = ptr - start
        if off < 0 or off >= (64 << shift):
            return (cls, 0, 'run-offrange')
        unit = (off >> shift) & 63
        continues = u64_at(bitmap + 16 + 2*8)
        c = (continues >> unit) >> 1
        ones = 0
        while c & 1:
            ones += 1
            c >>= 1
        return (cls, (1 + ones) << shift, 'run')
    if cls == HUGE_CLASS:
        bitmap = u64_at(page + 8)
        if bitmap == 0:
            return (cls, 0, 'huge-nobitmap')
        sz = u64_at(bitmap + 16 + 3*8)
        return (cls, sz, 'huge')
    return (cls, 0, 'badclass%d' % cls)

EVENTS = {}
def ev(name):
    e = EVENTS.get(name)
    if e is None:
        e = {'count':0, 'bytes':0, 'req_bin':collections.Counter(),
             'block_bin':collections.Counter(), 'req_bytes':0,
             'block_bytes':0, 'class':collections.Counter(),
             'errors':collections.Counter()}
        EVENTS[name] = e
    return e

def record_request(name, size, align):
    init_slabs()
    e = ev(name)
    e['count'] += 1
    e['req_bytes'] += size
    e['req_bin'][bin_label(size)] += 1
    cls, bs = good_class(size, align)
    e['class'][cls] += 1
    e['block_bin'][bin_label(bs)] += 1
    e['block_bytes'] += bs

def record_copy(name, n):
    e = ev(name)
    e['count'] += 1
    e['bytes'] += n
    e['req_bytes'] += n
    e['req_bin'][bin_label(n)] += 1

def on_copy(name, nreg):
    def stop():
        try:
            n = reg(nreg)
            record_copy(name, n)
        except Exception:
            ev(name)['errors']['exc'] += 1
        return False
    return stop

def on_rust_alloc(name, size_reg, align_reg):
    def stop():
        try:
            record_request(name, reg(size_reg), max(1, reg(align_reg)) if align_reg else 1)
        except Exception as ex:
            ev(name)['errors']['exc:' + type(ex).__name__ + ':' + str(ex)[:60]] += 1
        return False
    return stop

def on_rust_realloc(name, new_reg, old_reg, align_reg):
    def stop():
        try:
            new = reg(new_reg)
            align = max(1, reg(align_reg))
            e = ev(name)
            record_request(name, new, align)
            e['old_bytes'] = e.get('old_bytes', 0) + reg(old_reg)
        except Exception:
            ev(name)['errors']['exc'] += 1
        return False
    return stop

def on_capi_realloc(name, new_reg, align_reg, oldptr_reg):
    def stop():
        try:
            init_slabs()
            new = reg(new_reg)
            align = max(1, reg(align_reg)) if align_reg else 1
            e = ev(name)
            record_request(name, new, align)
            oldptr = reg(oldptr_reg)
            cls, bs, kind = block_size_at(oldptr)
            e['errors'][kind] += 1
        except Exception:
            ev(name)['errors']['exc'] += 1
        return False
    return stop

def on_free(name):
    def stop():
        try:
            init_slabs()
            ptr = reg('rdi')
            e = ev(name)
            e['count'] += 1
            cls, bs, kind = block_size_at(ptr)
            if cls is None:
                e['errors'][kind] += 1
                return False
            e['class'][cls] += 1
            e['block_bin'][bin_label(bs)] += 1
            e['block_bytes'] += bs
        except Exception:
            ev(name)['errors']['exc'] += 1
        return False
    return stop

class GridBP(gdb.Breakpoint):
    def __init__(self, spec, handler):
        super().__init__(spec, internal=True)
        self.handler = handler
    def stop(self):
        self.handler()
        return False

def install(name, handler):
    addr = CFG.get(name)
    if not addr:
        return
    GridBP('*0x%x' % addr, handler)

install('memcpy', on_copy('memcpy', 'rdx'))
install('memmove', on_copy('memmove', 'rdx'))
install('memset', on_copy('memset', 'rdx'))
install('memcmp', on_copy('memcmp', 'rdx'))
install('__memcpy_fwd', on_copy('__memcpy_fwd', 'rdx'))

install('rust_alloc', on_rust_alloc('rust_alloc', 'rdi', 'rsi'))
install('rust_realloc', on_rust_realloc('rust_realloc', 'rcx', 'rsi', 'rdx'))
install('rust_alloc_zeroed', on_rust_alloc('rust_alloc_zeroed', 'rdi', 'rsi'))
install('rust_dealloc', on_free('rust_dealloc'))

install('mi_malloc', on_rust_alloc('mi_malloc', 'rdi', None))
install('mi_zalloc', on_rust_alloc('mi_zalloc', 'rdi', None))
install('mi_malloc_aligned', on_rust_alloc('mi_malloc_aligned', 'rdi', 'rsi'))
install('mi_zalloc_aligned', on_rust_alloc('mi_zalloc_aligned', 'rdi', 'rsi'))
install('mi_realloc', on_capi_realloc('mi_realloc', 'rsi', None, 'rdi'))
install('mi_realloc_aligned', on_capi_realloc('mi_realloc_aligned', 'rsi', 'rdx', 'rdi'))
install('mi_free', on_free('mi_free'))

def on_malloc_size(name, size_reg):
    def stop():
        try:
            n = reg(size_reg)
            e = ev(name); e['count'] += 1; e['req_bytes'] += n
            e['req_bin'][bin_label(n)] += 1
        except Exception:
            ev(name)['errors']['exc'] += 1
        return False
    return stop

def on_count(name):
    def stop():
        ev(name)['count'] += 1
        return False
    return stop

install('libc_malloc', on_malloc_size('libc_malloc', 'rdi'))
install('libc_free', on_count('libc_free'))
install('libc_realloc', on_malloc_size('libc_realloc', 'rsi'))
install('libc_calloc', on_count('libc_calloc'))
end
run
python
import os
out = os.environ.get('MEASURE_OUT', '')
lines = []
for name in sorted(EVENTS):
    e = EVENTS[name]
    lines.append("COUNT\t%s\t%d" % (name, e['count']))
    if e['bytes']:
        lines.append("BYTES\t%s\t%d" % (name, e['bytes']))
    if e['req_bytes']:
        lines.append("REQ_BYTES\t%s\t%d" % (name, e['req_bytes']))
    if e['block_bytes']:
        lines.append("BLOCK_BYTES\t%s\t%d" % (name, e['block_bytes']))
    for k,v in sorted(e['errors'].items()):
        if v:
            lines.append("ERROR\t%s\t%s\t%d" % (name, k, v))
    for b,v in sorted(e['req_bin'].items()):
        lines.append("REQ_BIN\t%s\t%s\t%d" % (name, b, v))
    for b,v in sorted(e['block_bin'].items()):
        lines.append("BLOCK_BIN\t%s\t%s\t%d" % (name, b, v))
    for c,v in sorted(e['class'].items()):
        lines.append("CLASS\t%s\t%d\t%d" % (name, c, v))
text = "\n".join(lines) + "\n"
if out:
    open(out, 'w').write(text)
print("MEASURE_DONE rows=%d" % len(lines))
end
quit
