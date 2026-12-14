/* SPDX-License-Identifier: MIT OR Apache-2.0 */
typedef unsigned long long U;
typedef __uint128_t Q;
typedef struct { U pre[2], payload[4], post[2]; } Guarded;
extern void probe_status(U *, U, U);
extern void probe_public(U *, U, U);
#ifdef RINT
extern void probe_roundeven(U *, U, U);
#endif

static int check(Q raw) {
    const Q sign = (Q)1 << 127;
    const unsigned e = (raw >> 112) & 0x7fff;
    Q result = raw;
    if (e < 16383)
        result = raw & sign;
    else if (e < 16383 + 112)
        result = raw & ~(((Q)1 << (16383 + 112 - e)) - 1);
#ifdef RINT
    /* Integer-only nearest-even oracle. Carry can cross an exponent boundary. */
    const Q magnitude = raw & ~sign;
    const Q half = (Q)16382 << 112;
    if (e < 16383) {
        if (magnitude > half)
            result |= (Q)16383 << 112;
    } else if (e < 16383 + 112) {
        const unsigned shift = 16383 + 112 - e;
        const Q bit = (Q)1 << shift;
        const Q frac = magnitude & (bit - 1);
        const Q midpoint = bit >> 1;
        /* When e is 16383, the units bit lives in the implicit leading 1. */
#ifdef WRONG_TIE
        const int odd = e != 16383 && !(magnitude & bit);
#else
        const int odd = e == 16383 || (magnitude & bit) != 0;
#endif
        if (frac > midpoint || (frac == midpoint && odd))
            result += bit;
    }
    const unsigned status = result != raw
        || (e == 0x7fff && (magnitude & (((Q)1 << 112) - 1))) ? 16 : 0;
#else
    const unsigned status = result == raw ? 0 : 16;
#endif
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
#ifdef RINT
    /* Both words must be produced by this root, not inherited from status. */
    out.payload[0] = ~(U)result;
    out.payload[1] = ~(U)(result >> 64);
#endif
    probe_public(out.payload, (U)raw, (U)(raw >> 64));
    if (out.payload[0] != (U)result || out.payload[1] != (U)(result >> 64)) return 25;
#ifdef RINT
    if (out.pre[0] != marker || out.pre[1] != marker || out.post[0] != marker || out.post[1] != marker)
        return 26;
    out.payload[0] = ~(U)result;
    out.payload[1] = ~(U)(result >> 64);
    probe_roundeven(out.payload, (U)raw, (U)(raw >> 64));
    if (out.payload[0] != (U)result || out.payload[1] != (U)(result >> 64)) return 27;
#endif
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
#ifdef RINT
    /* Probe each fractional exponent on both sides of a tie. Where the
       format fits it, cover even/odd retained integers and the upward carry. */
    for (unsigned e = 16382; e < 16383 + 112; ++e) {
        const Q base = (Q)e << 112;
        const Q bit = (Q)1 << (16383 + 112 - e);
        const Q midpoint = bit >> 1;
        const Q cap = (Q)1 << 112;
        const Q anchors[] = {0, bit, cap >= bit ? cap - bit : 0};
        for (unsigned j = 0; j < 3; ++j) {
            if ((j == 1 && bit >= cap) || (j == 2 && bit >= cap / 2)) continue;
            for (int delta = -1; delta <= 1; ++delta) {
                Q v = base + anchors[j] + (e == 16382 ? 0 : midpoint) + delta;
                int rc = check(v); if (rc) return rc;
                rc = check(v | sign); if (rc) return rc;
            }
        }
    }
#endif
    return 0;
}
