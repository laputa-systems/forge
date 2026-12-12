typedef unsigned long long U;
typedef __uint128_t Q;
extern Q a_via_identity(Q), b_via_identity(Q);
extern Q c_a_via_partial(U,U,U,U,U,Q,U), c_b_via_partial(U,U,U,U,U,Q,U);
extern Q c_a_via_odd(U,U,U,U,U,U,U,Q,U), c_b_via_odd(U,U,U,U,U,U,U,Q,U);
extern U c_a_via_partial_tail(U,U,U,U,U,Q,U), c_b_via_partial_tail(U,U,U,U,U,Q,U);
extern U c_a_via_odd_tail(U,U,U,U,U,U,U,Q,U), c_b_via_odd_tail(U,U,U,U,U,U,U,Q,U);
extern Q a_new_split(Q,U,U,U,U,U,U), b_new_split(Q,U,U,U,U,U,U);
extern Q a_new_odd(Q,U,U,U,U,U,U,U,U), b_new_odd(Q,U,U,U,U,U,U,U,U);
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
    }
    return 0;
}
