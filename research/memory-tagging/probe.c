/*
 * Tagged-allocation probe (MT1 executable fixture) for the Arm MTE comparator.
 *
 * This is not Crabc and not the XSH allocator: it is a minimal tagged
 * allocator over one PROT_MTE arena that exercises allocation/free/realloc tag
 * lifecycle, use-after-free detection and overflow detection through the
 * documented Arm MTE interface (4-bit logical tag in bits 59:56, 16-byte tag
 * granule, synchronous tag check faults). It runs only as an emulator control
 * for the system guest booted by run-system.sh and does not qualify x86 MTT.
 *
 * Exit status: 0 all cases passed, 1 any case failed, 77 HWCAP2_MTE absent.
 */
#define _GNU_SOURCE
#include <errno.h>
#include <setjmp.h>
#include <signal.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/auxv.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <unistd.h>

#ifndef PR_SET_TAGGED_ADDR_CTRL
#define PR_SET_TAGGED_ADDR_CTRL 55
#endif
#ifndef PR_GET_TAGGED_ADDR_CTRL
#define PR_GET_TAGGED_ADDR_CTRL 56
#endif
#ifndef PR_TAGGED_ADDR_ENABLE
#define PR_TAGGED_ADDR_ENABLE (1UL << 0)
#endif
#ifndef PR_MTE_TCF_SYNC
#define PR_MTE_TCF_SYNC (1UL << 1)
#endif
#ifndef PR_MTE_TCF_MASK
#define PR_MTE_TCF_MASK ((1UL << 1) | (1UL << 2))
#endif
#ifndef PR_MTE_TAG_SHIFT
#define PR_MTE_TAG_SHIFT 3
#endif
#ifndef PR_MTE_TAG_MASK
#define PR_MTE_TAG_MASK (0xffffUL << PR_MTE_TAG_SHIFT)
#endif
#ifndef HWCAP2_MTE
#define HWCAP2_MTE (1UL << 18)
#endif
#ifndef SEGV_MTEAERR
#define SEGV_MTEAERR 8
#endif
#ifndef SEGV_MTESERR
#define SEGV_MTESERR 9
#endif
#ifndef PROT_MTE
#define PROT_MTE 0x20
#endif

#define GRANULE 16UL
#define TAG_SHIFT 56
#define TAG_MASK 0xFUL
#define ADDR_MASK 0x00FFFFFFFFFFFFFFUL
#define ARENA_SIZE (64UL * 1024UL)
#define MAX_BLOCKS 64

struct block {
    uintptr_t base;
    size_t size;
    size_t span;
    uint8_t tag;
    int live;
};

static unsigned char *arena;
static size_t arena_used;
static struct block blocks[MAX_BLOCKS];
static int nblocks;
static unsigned next_tag = 1;
static int passed, failed, skipped;

static sigjmp_buf fault_jmp;
static volatile sig_atomic_t fault_code;

static void segv_handler(int sig, siginfo_t *si, void *uc)
{
    (void)sig;
    (void)uc;
    fault_code = si->si_code;
    siglongjmp(fault_jmp, 1);
}

static void case_result(const char *name, int ok, const char *fmt, ...)
{
    va_list ap;
    printf("PROBE-CASE %s %s ", name, ok ? "PASS" : "FAIL");
    va_start(ap, fmt);
    vprintf(fmt, ap);
    va_end(ap);
    printf("\n");
    fflush(stdout);
    if (ok)
        passed++;
    else
        failed++;
}

static inline void mte_set_tags(void *base, size_t len, uint8_t tag)
{
    uintptr_t a = (uintptr_t)base & ~(GRANULE - 1);
    uintptr_t end = ((uintptr_t)base + len + GRANULE - 1) & ~(GRANULE - 1);

    for (; a < end; a += GRANULE) {
        uintptr_t xt = (a & ADDR_MASK) | ((uintptr_t)tag << TAG_SHIFT);
        __asm__ volatile("stg %0, [%1]" : : "r"(xt), "r"(a) : "memory");
    }
}

static inline uint8_t mte_load_alloc_tag(const void *p)
{
    uintptr_t res;

    __asm__ volatile("ldg %0, [%1]" : "=r"(res) : "r"((uintptr_t)p) : "memory");
    return (uint8_t)((res >> TAG_SHIFT) & TAG_MASK);
}

static inline uint8_t ptr_tag(const void *p)
{
    return (uint8_t)(((uintptr_t)p >> TAG_SHIFT) & TAG_MASK);
}

static void *talloc(size_t size)
{
    size_t span = (size + GRANULE - 1) & ~(GRANULE - 1);
    struct block *b;
    uintptr_t base;
    uint8_t tag;

    if (span == 0)
        span = GRANULE;
    if (nblocks >= MAX_BLOCKS || arena_used + span > ARENA_SIZE)
        return NULL;
    /* Tags 1..15 only: tag 0 is the untagged/initial value and would let a
     * stale pointer match a freed granule. */
    next_tag = (next_tag % 15) + 1;
    tag = (uint8_t)next_tag;
    next_tag = (next_tag % 15) + 1;
    base = (uintptr_t)(arena + arena_used);
    arena_used += span;
    mte_set_tags((void *)base, span, tag);
    b = &blocks[nblocks++];
    b->base = base;
    b->size = size;
    b->span = span;
    b->tag = tag;
    b->live = 1;
    return (void *)(base | ((uintptr_t)tag << TAG_SHIFT));
}

static struct block *block_of(void *p)
{
    uintptr_t base = (uintptr_t)p & ADDR_MASK;
    int i;

    for (i = 0; i < nblocks; i++)
        if (blocks[i].base == base)
            return &blocks[i];
    return NULL;
}

static void tfree(void *p)
{
    struct block *b = block_of(p);

    if (b == NULL || !b->live) {
        printf("probe: tfree of unknown or dead block\n");
        return;
    }
    /* Retag to 0: a stale pointer carries a nonzero tag and no longer matches. */
    mte_set_tags((void *)b->base, b->span, 0);
    b->live = 0;
}

static void *trealloc(void *p, size_t new_size)
{
    struct block *b = block_of(p);
    void *q;
    size_t keep;

    if (b == NULL || !b->live)
        return NULL;
    if (new_size <= b->span) {
        b->size = new_size;
        return p;
    }
    q = talloc(new_size);
    if (q == NULL)
        return NULL;
    keep = b->size < new_size ? b->size : new_size;
    memcpy(q, p, keep);
    tfree(p);
    return q;
}

/*
 * Run an access that must raise a synchronous tag check fault.
 * Returns 0 and sets *code when a signal was caught, -1 when the access
 * completed without faulting.
 */
static int expect_fault(volatile unsigned char *p, int is_write, int *code)
{
    fault_code = 0;
    if (sigsetjmp(fault_jmp, 1) == 0) {
        if (is_write)
            *p = 0x5a;
        else
            (void)*p;
        return -1;
    }
    *code = (int)fault_code;
    return 0;
}

static void check_fault_case(const char *name, volatile unsigned char *p,
                             int is_write, const char *what)
{
    int code = 0;
    int r = expect_fault(p, is_write, &code);

    if (r != 0) {
        case_result(name, 0, "%s did not fault", what);
        return;
    }
    if (code == SEGV_MTESERR)
        case_result(name, 1, "%s raised SIGSEGV si_code=SEGV_MTESERR(%d)", what, code);
    else if (code == SEGV_MTEAERR)
        case_result(name, 0, "%s raised asynchronous SEGV_MTEAERR(%d), expected SEGV_MTESERR", what, code);
    else
        case_result(name, 0, "%s raised SIGSEGV with unexpected si_code=%d", what, code);
}

int main(void)
{
    unsigned long hwcap2;
    struct sigaction sa;
    void *p1, *p2, *p3, *q;
    uint8_t t1, t2, atag;
    int ok;

    setvbuf(stdout, NULL, _IOLBF, 0);
    printf("probe: Arm MTE tagged-allocation probe (emulator control, not Crabc/XSH)\n");

    hwcap2 = getauxval(AT_HWCAP2);
    printf("probe: AT_HWCAP2=0x%lx HWCAP2_MTE=%d\n", hwcap2,
           (hwcap2 & HWCAP2_MTE) ? 1 : 0);
    if (!(hwcap2 & HWCAP2_MTE)) {
        printf("probe: SKIP no HWCAP2_MTE on this target\n");
        return 77;
    }
    fflush(stdout);

    memset(&sa, 0, sizeof(sa));
    sa.sa_sigaction = segv_handler;
    sigemptyset(&sa.sa_mask);
    sa.sa_flags = SA_SIGINFO;
    if (sigaction(SIGSEGV, &sa, NULL) != 0) {
        printf("probe: sigaction failed: %s\n", strerror(errno));
        return 1;
    }

    ok = prctl(PR_SET_TAGGED_ADDR_CTRL,
               (unsigned long)(PR_TAGGED_ADDR_ENABLE | PR_MTE_TCF_SYNC |
                               PR_MTE_TAG_MASK),
               0UL, 0UL, 0UL) == 0;
    if (ok) {
        long ctrl = prctl(PR_GET_TAGGED_ADDR_CTRL, 0UL, 0UL, 0UL, 0UL);
        ok = ctrl >= 0 && (ctrl & PR_TAGGED_ADDR_ENABLE) &&
             (ctrl & PR_MTE_TCF_MASK) == PR_MTE_TCF_SYNC;
        case_result("prctl_sync_mode", ok, "ctrl=0x%lx", ctrl);
    } else {
        case_result("prctl_sync_mode", 0, "prctl failed: %s", strerror(errno));
    }

    arena = mmap(NULL, ARENA_SIZE, PROT_READ | PROT_WRITE | PROT_MTE,
                 MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (arena == MAP_FAILED) {
        printf("probe: mmap PROT_MTE failed: %s\n", strerror(errno));
        return 1;
    }
    printf("probe: arena=%p size=%lu PROT_MTE=0x%x\n", (void *)arena,
           (unsigned long)ARENA_SIZE, PROT_MTE);
    fflush(stdout);

    /* 1. Allocation: tag publication before the pointer escapes, then read/write. */
    p1 = talloc(64);
    t1 = ptr_tag(p1);
    atag = mte_load_alloc_tag(p1);
    ok = p1 != NULL && t1 != 0 && t1 == atag;
    if (ok) {
        memset(p1, 0x41, 64);
        ok = ((unsigned char *)p1)[0] == 0x41 && ((unsigned char *)p1)[63] == 0x41;
    }
    case_result("alloc_tag_and_rw", ok,
                "ptr_tag=%u alloc_tag=%u", t1, atag);

    /* 2. Distinct live allocations get distinct tags. */
    p2 = talloc(64);
    t2 = ptr_tag(p2);
    ok = p2 != NULL && t2 != t1 && mte_load_alloc_tag(p2) == t2 &&
         mte_load_alloc_tag(p1) == t1;
    case_result("adjacent_distinct_tags", ok, "tag1=%u tag2=%u", t1, t2);

    /* 3. Use-after-free on read and on write in synchronous mode. */
    p3 = talloc(32);
    memset(p3, 0x33, 32);
    tfree(p3);
    check_fault_case("uaf_read", (volatile unsigned char *)p3, 0, "freed read");
    check_fault_case("uaf_write", (volatile unsigned char *)p3, 1, "freed write");

    /* 4. Overflow into the next allocation's granule (read and write). */
    {
        void *a = talloc(16);
        void *b = talloc(16);
        ok = a != NULL && b != NULL && ptr_tag(a) != ptr_tag(b);
        if (ok) {
            memset(a, 0x11, 16);
            memset(b, 0x22, 16);
            check_fault_case("overflow_read",
                             (volatile unsigned char *)(((uintptr_t)a) + 16), 0,
                             "overflow read at +16");
            check_fault_case("overflow_write",
                             (volatile unsigned char *)(((uintptr_t)a) + 16), 1,
                             "overflow write at +16");
        } else {
            case_result("overflow_read", 0, "setup failed");
            case_result("overflow_write", 0, "setup failed");
        }
    }

    /* 5. Within-granule overrun is expected to escape detection: record it as
     * the documented exclusion rather than a failure of the probe. */
    {
        void *a = talloc(1);
        volatile unsigned char *q = (volatile unsigned char *)(((uintptr_t)a) + 8);
        fault_code = 0;
        if (sigsetjmp(fault_jmp, 1) == 0) {
            *q = 0x7e;
            case_result("same_granule_overrun", 1,
                        "write at +8 of a 1-byte allocation did not fault (granule limit confirmed)");
        } else {
            case_result("same_granule_overrun", 0,
                        "unexpected fault si_code=%d inside the allocation granule",
                        (int)fault_code);
        }
    }

    /* 6. realloc in place keeps pointer, tag and contents. */
    {
        void *a = talloc(32);
        unsigned char *pa = a;
        memset(a, 0x55, 32);
        q = trealloc(a, 32);
        ok = q == a && memcmp(pa, "\x55\x55\x55\x55", 4) == 0 &&
             ptr_tag(q) == ptr_tag(a);
        case_result("realloc_in_place", ok, "old=%p new=%p tag=%u", a, q,
                    ptr_tag(q));
    }

    /* 7. realloc move: new tag, contents preserved, old pointer detects UAF. */
    {
        void *a = talloc(32);
        unsigned char saved[32];
        uint8_t old_tag = ptr_tag(a);
        int code = 0;
        memset(a, 0x66, 32);
        memcpy(saved, a, 32);
        q = trealloc(a, 256);
        ok = q != NULL && q != a && ptr_tag(q) != old_tag &&
             memcmp(q, saved, 32) == 0 && ((unsigned char *)q)[31] == 0x66;
        case_result("realloc_move_preserves", ok,
                    "old=%p(new_tag=%u) new=%p(tag=%u)", a, old_tag, q,
                    ptr_tag(q));
        if (q != NULL) {
            int r = expect_fault((volatile unsigned char *)a, 0, &code);
            case_result("realloc_old_pointer_uaf",
                        r == 0 && code == SEGV_MTESERR,
                        r == 0 ? "si_code=%d" : "old pointer did not fault",
                        code);
            tfree(q);
        } else {
            case_result("realloc_old_pointer_uaf", 0, "realloc returned NULL");
        }
    }

    /* 8. Free then reuse: a fresh allocation receives a different tag, so the
     * stale pointer is still detected. */
    {
        void *a = talloc(32);
        uint8_t old_tag = ptr_tag(a);
        int code = 0;
        memset(a, 0x77, 32);
        tfree(a);
        q = talloc(32);
        ok = q != NULL && ptr_tag(q) != old_tag && mte_load_alloc_tag(q) == ptr_tag(q);
        case_result("free_reuse_new_tag", ok, "old_tag=%u new_tag=%u",
                    old_tag, ptr_tag(q));
        if (q != NULL) {
            int r = expect_fault((volatile unsigned char *)a, 0, &code);
            case_result("free_reuse_stale_pointer",
                        r == 0 && code == SEGV_MTESERR,
                        r == 0 ? "si_code=%d" : "stale pointer did not fault",
                        code);
            memset(q, 0x78, 32);
        }
    }

    /* 9. Tagged pointer across a foreign boundary (syscall write): the kernel
     * must ignore the top-byte tag when copying from userspace. */
    {
        char *m = talloc(32);
        long n;
        memcpy(m, "TAGBOUND\n", 9);
        n = write(1, m, 9);
        case_result("tagged_pointer_boundary", n == 9,
                    "write(1, tagged_ptr, 9) returned %ld", n);
    }

    printf("probe: PROBE-DONE pass=%d fail=%d skip=%d\n", passed, failed, skipped);
    fflush(stdout);
    return failed == 0 ? 0 : 1;
}
