/* Synthetic exact-copy provider for the R4 first-checkpoint fixture. */

#ifndef PROVIDER_NAME
#define PROVIDER_NAME "copy"
#endif
#ifndef PROVIDER_VERSION
#define PROVIDER_VERSION "crabc.copy.v1"
#endif
#ifndef PROVIDER_EXTENT
#define PROVIDER_EXTENT 16
#endif

#define STR_(x) #x
#define STR(x) STR_(x)

__attribute__((section(".provider.contract"), used))
const char provider_contract[] =
    "provider=" PROVIDER_NAME "\n"
    "version=" PROVIDER_VERSION "\n"
    "copy_extent=" STR(PROVIDER_EXTENT) "\n";

void provider_copy(unsigned char *dst, const unsigned char *src)
{
    for (unsigned i = 0; i < (unsigned)PROVIDER_EXTENT; ++i) {
        dst[i] = src[i];
    }
}

#ifdef PROVIDER_ALT
__attribute__((used)) static const char provider_alt_marker[] = "substituted-bytes";
#endif
