/* SPDX-License-Identifier: MIT OR Apache-2.0 */
typedef unsigned long long U;
typedef __uint128_t Q;
typedef struct { U pre[2], payload[4], post[2]; } Guarded;
extern void probe_status(U *, U, U);
extern void probe_public(U *, U, U);

static int check(Q raw) {
    const Q sign = (Q)1 << 127;
    const unsigned e = (raw >> 112) & 0x7fff;
    Q result = raw;
    if (e < 16383)
        result = raw & sign;
    else if (e < 16383 + 112)
        result = raw & ~(((Q)1 << (16383 + 112 - e)) - 1);
    const unsigned status = result == raw ? 0 : 16;
#if defined(CEIL) || defined(FLOOR)
    const int negative = (raw & sign) != 0;
#ifdef CEIL
    const int away = !negative;
#else
    const int away = negative;
#endif
    if (status && away) {
        if (e < 16383) result = (raw & sign) | ((Q)16383 << 112);
        else result += (Q)1 << (16383 + 112 - e);
    }
#endif
    const U marker = 0xdeadbeef45c3b2a1ULL;
    _Alignas(16) Guarded out = {{marker, marker}, {marker, marker, marker, marker}, {marker, marker}};
    if ((U)out.payload & 15) return 21;
    probe_status(out.payload, (U)raw, (U)(raw >> 64));
    if (out.pre[0] != marker || out.pre[1] != marker || out.post[0] != marker || out.post[1] != marker)
        return 22;
    if (out.payload[0] != (U)result || out.payload[1] != (U)(result >> 64)) return 23;
#ifdef PACK_STATUS
    if ((unsigned char)out.payload[1] != status) return 24;
#else
    if ((unsigned char)out.payload[2] != status) return 24;
#endif
    probe_public(out.payload, (U)raw, (U)(raw >> 64));
    if (out.payload[0] != (U)result || out.payload[1] != (U)(result >> 64)) return 25;
    if (out.pre[0] != marker || out.pre[1] != marker || out.post[0] != marker || out.post[1] != marker)
        return 26;
    return 0;
}

int fixture(void) {
    const Q sign = (Q)1 << 127;
    const Q fractions[] = {0, 1, (Q)1 << 63, (Q)1 << 64, (Q)1 << 111, ((Q)1 << 112)-1};
    for (unsigned e = 0; e < 32768; e++)
        for (unsigned n = 0; n < sizeof(fractions)/sizeof(*fractions); n++) {
            Q raw = (Q)e << 112 | fractions[n];
            int rc = check(raw); if (rc) return rc;
            rc = check(raw|sign); if (rc) return rc;
        }
    return 0;
}
