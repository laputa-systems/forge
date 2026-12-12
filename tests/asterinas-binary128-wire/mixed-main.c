typedef unsigned long long U;
typedef __uint128_t Q;
extern Q a_via_identity(Q), b_via_identity(Q);
extern Q c_a_via_partial(U,U,U,U,U,Q,U), c_b_via_partial(U,U,U,U,U,Q,U);
extern Q c_a_via_odd(U,U,U,U,U,U,U,Q,U), c_b_via_odd(U,U,U,U,U,U,U,Q,U);
extern U c_a_via_partial_tail(U,U,U,U,U,Q,U), c_b_via_partial_tail(U,U,U,U,U,Q,U);
extern U c_a_via_odd_tail(U,U,U,U,U,U,U,Q,U), c_b_via_odd_tail(U,U,U,U,U,U,U,Q,U);
extern Q a_new_split(Q,U,U,U,U,U,U), b_new_split(Q,U,U,U,U,U,U);
extern Q a_new_odd(Q,U,U,U,U,U,U,U,U), b_new_odd(Q,U,U,U,U,U,U,U,U);
extern Q a_to_bits(Q), b_to_bits(Q), a_from_bits(Q), b_from_bits(Q);
extern Q a_bits_roundtrip(Q), b_bits_roundtrip(Q);
extern Q c_a_q_split_bits(U,U,U,U,U,Q,U), c_b_q_split_bits(U,U,U,U,U,Q,U);
extern Q a_i_split_bits(U,U,U,U,U,Q,U), b_i_split_bits(U,U,U,U,U,Q,U);
extern U a_i_split_tail(U,U,U,U,U,Q,U), b_i_split_tail(U,U,U,U,U,Q,U);
extern Q c_a_q_odd_bits(U,U,U,U,U,U,U,Q,U), c_b_q_odd_bits(U,U,U,U,U,U,U,Q,U);
extern Q a_i_odd_bits(U,U,U,U,U,U,U,Q,U), b_i_odd_bits(U,U,U,U,U,U,U,Q,U);
extern U a_i_odd_tail(U,U,U,U,U,U,U,Q,U), b_i_odd_tail(U,U,U,U,U,U,U,Q,U);
extern Q a_exact_raw_to(Q), b_exact_raw_to(Q), a_exact_raw_from(Q), b_exact_raw_from(Q);
static const U limb[][2] = {
    {0,0}, {0,0x8000000000000000ull}, {1,0}, {0xffffffffffffffffull,0x0000ffffffffffffull},
    {0,0x7fff000000000000ull}, {0,0xffff000000000000ull},
    {1,0x7fff000000000000ull}, {0x123456789abcdef0ull,0xffff800000000000ull},
    {0x5555555555555555ull,0xaaaaaaaaaaaaaaaaull}
};
int fixture(void) {
    for(unsigned i=0;i<sizeof limb/sizeof *limb;i++) {
        const Q q=((Q)limb[i][1]<<64)|limb[i][0];
        if(a_via_identity(q)!=q || b_via_identity(q)!=q) return 11;
        if(c_a_via_partial(1,2,3,4,5,q,6)!=q || c_b_via_partial(1,2,3,4,5,q,6)!=q) return 12;
        if(c_a_via_odd(1,2,3,4,5,6,7,q,8)!=q || c_b_via_odd(1,2,3,4,5,6,7,q,8)!=q) return 13;
        if(c_a_via_partial_tail(1,2,3,4,5,q,6)!=6 || c_b_via_partial_tail(1,2,3,4,5,q,6)!=6) return 14;
        if(c_a_via_odd_tail(1,2,3,4,5,6,7,q,8)!=8 || c_b_via_odd_tail(1,2,3,4,5,6,7,q,8)!=8) return 15;
        if(a_new_split(q,1,2,3,4,5,6)!=q || b_new_split(q,1,2,3,4,5,6)!=q) return 16;
        if(a_new_odd(q,1,2,3,4,5,6,7,8)!=q || b_new_odd(q,1,2,3,4,5,6,7,8)!=q) return 17;
        if(a_to_bits(q)!=q || b_to_bits(q)!=q) return 18;
        if(a_from_bits(q)!=q || b_from_bits(q)!=q) return 19;
        if(a_bits_roundtrip(q)!=q || b_bits_roundtrip(q)!=q) return 20;
        if(c_a_q_split_bits(1,2,3,4,5,q,6)!=q || c_b_q_split_bits(1,2,3,4,5,q,6)!=q) return 21;
        if(a_i_split_bits(1,2,3,4,5,q,6)!=q || b_i_split_bits(1,2,3,4,5,q,6)!=q) return 22;
        if(a_i_split_tail(1,2,3,4,5,q,6)!=6 || b_i_split_tail(1,2,3,4,5,q,6)!=6) return 23;
        if(c_a_q_odd_bits(1,2,3,4,5,6,7,q,8)!=q || c_b_q_odd_bits(1,2,3,4,5,6,7,q,8)!=q) return 24;
        if(a_i_odd_bits(1,2,3,4,5,6,7,q,8)!=q || b_i_odd_bits(1,2,3,4,5,6,7,q,8)!=q) return 25;
        if(a_i_odd_tail(1,2,3,4,5,6,7,q,8)!=8 || b_i_odd_tail(1,2,3,4,5,6,7,q,8)!=8) return 26;
        if(a_exact_raw_to(q)!=q || b_exact_raw_to(q)!=q) return 27;
        if(a_exact_raw_from(q)!=q || b_exact_raw_from(q)!=q) return 28;
    }
    return 0;
}
