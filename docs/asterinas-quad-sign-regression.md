# Pinned Forge sign integration regression

Tested source: `baa50844f6355240cbed4195c489311a417256c4`. Backend SHA-256:
`7da970f2a70408a5e06cd3b63d4b23f89cf2cfa319844df4515d29673283c35f`.
Pinned Rust Nov 9 `5b7b37aefcb5b2fba3c2392bc9065b9e4602d494` and raw OSDK argv
SHA-256 `f82ba3bb581ffe564611a725b477587365e6c5447684003c6628ae5d49029a0c`.
Existing exact-source fixture launchers ran in pinned Alpine with no LLVM fallback.
All prior 22 provider objects and ordinary min/max (23 total) were unchanged.
FixDI, FixTI and PowI matched byte-for-byte against an exact antecedent replay
(71a4c151 code plus source-plan docs only; antecedent backend SHA-256
`8fa772ccf69a68300088d5fedd999227791342ea30e730b0ee46868b3acedfa9`).

| Scope | Matching ET_REL SHA-256 | Reference |
| --- | --- | --- |
| `__extenddftf2` | `c1a244e16f421926071b0f48eae68ebf01a23fb0bab6a9f5499c5ecfa2be4024` | Published pin |
| `__extendhftf2` | `c01c2d4d0a8ea542c3ab159b3ecd4778456e592760b4853d7d2f2b51c3e4d0ae` | Published pin |
| `__extendsftf2` | `4b1c43fc3cef20a147e737e0f23f9e2cdc9fabcdb364bb6534378dc55c0e5783` | Published pin |
| `__floatditf` | `a43af8b5728208534ea0575f7fbc8ca0964c0d51d4250b8288f880d8510aff96` | Published pin |
| `__floatunditf` | `a09cb6d35ea62f627d01a0c0a493102ee496230b312a5b11753660d342b121ed` | Published pin |
| `__trunctfhf2` | `57e3b7d00ced7d52241c4d6a712b29cbbcf30f9c1aca215faedc8a1f97b2027b` | Published pin |
| `__trunctfsf2` | `0a5108713e9794a1d4af71a906ffd4c95d4f5125a52c1a4e4616896171a94a68` | Published pin |
| `add` | `8186f7c7dea2a3834ff3bd8035b6d24d6e9af3e98c20b3cd17a3b7a2c443ef0e` | Published pin |
| `ceil-object` | `ccd7965b70a0f9c98dbbb6493675305a21431ce24bd15a1958fd155fa4f02ea2` | Published pin |
| `cmp` | `8c7969312726dea6e9086d40a1567d26562cfd47cabd8c718eb87e7aa4445bf5` | Published pin |
| `div` | `2b8cf8f707c851ef1ecb905354938127a69e26e1519f109d770333f505741a7e` | Published pin |
| `floatti` | `42b0671dcecda443af42205fbc0d786015a86892a017d2348691b4227029d7a5` | Published pin |
| `floor-object` | `74b2a5b9c04b42d7a129d7bc0249345895f2061e40b9bc165fd48e4fd62ce3f0` | Published pin |
| `minmax-object` | `bff59a82d426d6c211f8a90ff84cd669bf88e5f8d94e8341b5af7b67e6235f4a` | Published pin |
| `mul` | `2f36ff4f7fa265c86244dea13fc0ada63f35a965aa0e73a20036fa81b92e70b3` | Published pin |
| `narrow` | `6cefb1b2b7f44d753b585d2d18d946a4b09a19572af5e7745595ee2e02fc8ebc` | Published pin |
| `si` | `e58bcf3c3a5d02a3db17d205f0752ac9ef663068c03eec2ae798155db115c476` | Published pin |
| `sub` | `23cd798387c30c1ad143a257b835b9e727e1c8c6e0b8bf4abdb98279f47ef6e4` | Published pin |
| `trunc-object` | `6b6a2ea6e8db73724c2d3806d8c44eed39e56a22f4ed3ea059455324a12aefb0` | Published pin |
| `wide-shift` | `6d8f7ffad34a207ed1f7680bd8de742af9947be6b169b970b51466a02b9c9cbd` | Published pin |
| `fix` | `895046f45ae62840b5e15b053c293d09263949e4467a13404563d57d32141039` | Exact antecedent byte compare |
| `fixti` | `b8bf7c019bab320dc600b8d32cc31d850b1a14ac2c0c66d9a2d7572bbce9d496` | Exact antecedent byte compare |
| `powi` | `f07a2e09a6aa6561baba765495ebaf214108421b38a127aad5eaf2fd7281f973` | Exact antecedent byte compare |

The default refusal still reports `cbrtf -> __addsf3` in CGU .00, exactly
matching antecedent stderr SHA-256
`29210e15ca96b0ff5c388cb526fe5c09026614ba98c1faabaaaaeb29a53c16f5`
and producing no archive or object. Ten shared controls passed:
`wide-shift-refused`, `div-object-refused`, `div-refused`, `sub-refused`,
`powi-refused`, `sign-missing-scope`, `sign-conflict`, `sign-inventory`,
`minmax-missing-scope` and `minmax-conflict`. The older add+compare and
newer sign+ceil selector pairs refused with no artifact. The sign and trunc
object emitters refused to overwrite existing sentinel bytes.

This receipt supports advancing the canonical **review** ref to the tested
commit only. No complete archive, release, defaults, or guest qualification.
