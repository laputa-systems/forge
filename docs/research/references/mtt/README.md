# x86 Memory Tagging Technology (formerly ChkTag)

[Research brief and activation gates](../../meta-isa-memory-tagging.md) · Documentation only.
These are design-phase specifications. Page numbers are one-based PDF pages.
The index is editorial. The original PDFs control all normative language.

## Snapshot and rights

Retrieved and extracted 2026-12-19. Both covers give 2026-12-15, revision 1.0.
The [upstream index](https://github.com/x86ag/mtt/blob/3a727a838c0376b1a11eeeb85dce79e7432ed8e5/README.adoc)
still lists AMD and LLVM patches as forthcoming. No newer release located.
The recorded commit was still HEAD. Intel's URL can change independently.

| ID and archive | Publisher source | Bytes | SHA-256 of PDF | Git blob SHA-1 |
|---|---|---:|---|---|
| B · [Converged baseline](baseline.pdf), 70 pages | [x86ag/mtt at 3a727a838c0376b1a11eeeb85dce79e7432ed8e5](https://github.com/x86ag/mtt/blob/3a727a838c0376b1a11eeeb85dce79e7432ed8e5/doc/x86-mtt-arch-spec.pdf) | 814190 | `cc5cc0637d37c3f878efb61cb62eb345145cf04ab2d3d9657cd86b2396cce47a` | `6846cbd9514e6932c2ef7c50c8a6dbb5dcd3e97a` |
| I · [Intel supplement](intel.pdf), 360992-001, 12 pages | [Intel 935375](https://cdrdv2.intel.com/v1/dl/getContent/935375), outside Git | 115713 | `07f48fc8a018e2cc9febac513a74777d22dc801d093b2c2419dcb0dfe3321d16` | `c0d76238835e171764151daf9bfe0f80af3a73bf` (archive only) |

Read page 2 of each before reuse. B © 2026 Intel and AMD permits complete verbatim
publication with every notice intact. I © 2026 Intel permits unmodified publication.
Both withhold modification and derivative rights. Keep the original bytes under
their own terms. No clear grant for publishing reformatted text or OCR.
Intel's 0BSD exception applies only to explicitly identified Sample Code.
Both notices also address implementations, patents, feedback and legal analysis.

## Architectural index

| Topic | Specification facts | Locator |
|---|---|---|
| Address | Pointer tag occupies bits 60–57. Active data masking replicates bit 56 over these bits before canonicality checks. | B §3.1.4.6 p22, §5.1.2 p48 |
| Storage | Software maintains linear tag tables. One byte covers two aligned granules. Address bit 4 (16 B) or 6 (64 B) selects low/high nibble. Invert the nibble for high addresses before comparison. | B §3.1.4.1 pp12–15, §5.1.2 pp48–49 |
| Discovery | CPUID leaf 7 subleaf 1 ECX[6], CR4[33], MTT_LO (6E8h) and MTT_HI (6E9h). Each MSR has base [12:8], granularity [7], mode [1:0]. Consult reserved fields before writes. Checks require 64-bit mode. | B ch2 p8, §§3.1.4.2–5 pp16–21, figs 3.4–6 |
| Coverage | Standalone checks cover fixed sizes or ranges without performing the corresponding data operation. Eligible {ct} forms combine checks with accesses. Store-only mode can skip load checks. Legacy 64-bit execution can silently treat checks as NOPs. | B §3.1.4.5 p20, §3.1.4.14 pp28–29, §§5.1.1–3 pp46–50 |
| Encoding | CHKLDTAG uses 0F 1C with memory ModR/M and reg field 1–7 for 1–64 bytes in powers of two. Consult each encoding separately for prefixes, valid modes and operand constraints. | B ch6 p52, §§7.3–6 pp58–65, §4.2.4 p42 |
| Faults | Tag mismatch raises #TV (vector 22) with error code. A tag read can instead fault on translation. PFEC.TAGRD bit 8 identifies that read and CR2 then identifies the tag address. FRED event data and VM exits have distinct reporting rules. Fault order comes from §3.1.4.9, independent of helper listing order. | B §§3.1.4.7–9 pp22–24, §5.1 p46 |
| OS | Account for per-process low state, high state, table mappings and optional tag caches. A table write alone is insufficient evidence of fresh checks. Review INVTAG scope and ordering. CLWB does not invalidate. | B §3.1.4.4 pp16–19, §§3.1.4.10–12 pp25–27, §7.7 pp66–68 |
| Intel VMX | Check guest/host MTT_HI entry and exit controls, reserved bits, #TV qualification and conditional EPT bit 17. REP checking order can differ across migration targets. Active MTT overrides LAM for that address. | I §§3.1.1–6 pp7–9, §3.2.3 p10. See also TSX aborts in §3.2.10 p12. |

**Arm comparison.** [Linux arm64 MTE, Introduction and Tag Check Faults](https://github.com/torvalds/linux/blob/master/Documentation/arch/arm64/memory-tagging-extension.rst)
describes bits 59–56, 16-byte allocation tags and configurable checking on tagged
mappings including asynchronous reporting. Do not import that ABI or fault model
into x86 instrumentation (B §§3.1.4.6–8 pp22–24 and §3.1.4.14 p28).

## Research questions, without implementation authority

- **Crabc** — Can allocation publish initialized tags before pointers escape, retire
  tags safely on free and handle both realloc outcomes, shared granules, aliases
  and concurrent reuse? Test invalidation visibility across CPUs against B
  §§3.1.4.11–12 pp25–27. Same-tag reuse and within-granule overruns can escape detection.
- **Forge** — Inventory loads, stores, RMW, bulk operations and foreign boundaries.
  Before eliminating a check, prove dominance on every path, full granule coverage,
  equivalent access mode, unchanged pointer tag, table state, mappings and lifetime,
  and preserved faults, ordering and restart progress. Unknown calls or concurrent
  retagging defeat a simple same-address proof. See B §3.1.4.9 p24,
  §3.1.4.16 p31 and §5.1 pp46–50.
- **Asterinas** — What ABI covers context switches, fork/COW, signals, table faults,
  guest migration and fallback? Require a verified executable target and independent
  negative tests before claiming enforcement. Intel VMX details do not establish AMD behavior.

## Reproduce and inspect locally

From this directory, use a scratch directory for downloads and search output.
Omit the downloads for offline use and read the archived PDFs directly.

```sh
set -eu
tmp=$(mktemp -d)
curl -fLsS https://raw.githubusercontent.com/x86ag/mtt/3a727a838c0376b1a11eeeb85dce79e7432ed8e5/doc/x86-mtt-arch-spec.pdf -o "$tmp/baseline.pdf"
curl -fLsS https://cdrdv2.intel.com/v1/dl/getContent/935375 -o "$tmp/intel.pdf"
for doc in baseline intel
do
  cmp "$doc.pdf" "$tmp/$doc.pdf"
  shasum -a 256 "$doc.pdf"
  git hash-object "$doc.pdf"
  pdftotext -layout -enc UTF-8 "$doc.pdf" "$tmp/$doc.txt"
  awk 'BEGIN{RS="\f"} {print NR, length($0)}' "$tmp/$doc.txt"
done
pdftoppm -singlefile -f 17 -r 240 -png baseline.pdf "$tmp/register"
tesseract "$tmp/register.png" stdout --psm 11
```

Poppler 25.03.0 layout extraction retained form feeds, running heads and page
numbers. All 70 + 12 pages yielded text with no U+FFFD. Independent MuPDF
text comparison by page found the largest token differences on B pp16–18,
22–23 (rotated labels). Render spot checks included those pages, B table 3.3
p28, helper p46, encoding and exceptions pp58–59 and I p8. OCR is diagnostic
only. Rotated fields fragment, subscripts flatten (B p16 binary one can read
as decimal 12), and table columns and pseudocode line numbers can interleave.
Never infer bit positions, branch scope, reserved behavior or diagram edges
from flattened text. Render the relevant page and check the original before
quoting or coding. No silent corrections or full visual certification.
