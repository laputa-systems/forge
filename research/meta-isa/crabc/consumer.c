/* Consumer that assumes the provider's 16-byte exact-copy contract. */

#include <stdio.h>

void provider_copy(unsigned char *dst, const unsigned char *src);

int main(void)
{
    unsigned char src[16];
    unsigned char dst[32];
    for (unsigned i = 0; i < sizeof(src); ++i) {
        src[i] = (unsigned char)(0xa0u + i);
    }
    for (unsigned i = 0; i < sizeof(dst); ++i) {
        dst[i] = 0x5au;
    }

    provider_copy(dst + 8, src);

    for (unsigned i = 0; i < 8; ++i) {
        if (dst[i] != 0x5au) {
            return 1;
        }
    }
    for (unsigned i = 0; i < sizeof(src); ++i) {
        if (dst[8 + i] != src[i]) {
            return 1;
        }
    }
    for (unsigned i = 8 + sizeof(src); i < sizeof(dst); ++i) {
        if (dst[i] != 0x5au) {
            return 1;
        }
    }
    puts("positive: provider copy extent 16 verified");
    return 0;
}
