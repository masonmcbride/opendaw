type Ptr = *mut core::ffi::c_void;
// Compiler-emitted routines for freestanding x64 builds.
#[unsafe(no_mangle)]
pub static _fltused: u32 = 0;
#[allow(dead_code)]
#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "C" {
    fn __chkstk();
    fn memcmp(a: Ptr, b: Ptr, n: usize) -> i32;
    fn memcpy(a: Ptr, b: Ptr, n: usize) -> Ptr;
    fn memmove(a: Ptr, b: Ptr, n: usize) -> Ptr;
    fn memset(a: Ptr, val: i32, n: usize) -> Ptr;
}
