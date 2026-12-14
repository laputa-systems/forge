# Pinned Asterinas quad rounding and half-width review

This isolated review checkpoint ports the checked halves of
`441446c30d3a90c230c003f0a1eae8b1ee753cb1` (ceil/floor status) and
`fabc74fce334bce491dde24f9be724e69874cf43` (half-width) onto
`a58a00473be347cc80788f5e55debd3084ac74ca`. Existing opt-in modes are
preserved; no default, target admission, LLVM fallback or full archive
publication changes.

Use each fixture README and the exact Nov 9 captured OSDK compiler-builtins
argv. From one pinned Alpine Forge backend (SHA-256
`50b69f71814ae886d8323b04b985a68f4b0f69d9d0c5ba2c23e4421e469d6b28`),
all five independent scratch relocatables matched their previously
qualified objects byte for byte:

| Root | Scratch object SHA-256 |
| --- | --- |
| `ceilf128` + hidden status | `ccd7965b70a0f9c98dbbb6493675305a21431ce24bd15a1958fd155fa4f02ea2` |
| `floorf128` + hidden status | `74b2a5b9c04b42d7a129d7bc0249345895f2061e40b9bc165fd48e4fd62ce3f0` |
| `truncf128` + hidden status control | `6b6a2ea6e8db73724c2d3806d8c44eed39e56a22f4ed3ea059455324a12aefb0` |
| `__extendhftf2` | `c01c2d4d0a8ea542c3ab159b3ecd4778456e592760b4853d7d2f2b51c3e4d0ae` |
| `__trunctfhf2` | `57e3b7d00ced7d52241c4d6a712b29cbbcf30f9c1aca215faedc8a1f97b2027b` |

Forge-only static oracles and separate LLVM baselines pass: each rounding
object checks 393,216 encodings via both public and status roots. Width
checks 65,536 and 585,024 encodings. Wrong status placement, swapped
limbs, wrong NaN/tie oracle and omitted supplier controls failed as
expected. Native code audit passes rounding closures with 27, 25 and 21
reachable functions. Width data audits match exact independent
caller/diagnostic ownership for both objects, accounting for the known
duplicate narrow location. The two width fixture ELF hashes changed in
this replay despite unchanged provider objects; the static link/map and
value checks, not byte equality of the test executable, are the gate.

This is not an acceptance of a complete compiler-builtins archive, a
production link, or guest boot.
