// Let the C++ driver interpret Forge cleanup and catch-all actions.
#include <unwind.h>
extern "C" _Unwind_Reason_Code __gxx_personality_v0(int, _Unwind_Action, uint64_t, _Unwind_Exception *, _Unwind_Context *);
extern "C" _Unwind_Reason_Code rust_eh_personality(int v, _Unwind_Action a, uint64_t c, _Unwind_Exception *e, _Unwind_Context *x) {
  return __gxx_personality_v0(v, a, c, e, x);
}
