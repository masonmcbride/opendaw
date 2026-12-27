//! Optional native processing module. The application also links these same
//! functions directly, so a normal installation requires only the executable.
#![no_std]
#[allow(dead_code, unused_imports)]
mod engine;
#[cfg(windows)]
mod winrt;
use engine::processor::{ABI, Processor};

#[unsafe(no_mangle)]
pub extern "C" fn opendaw_processor_v1(request: &[u32; 9]) -> *const Processor {
    if *request != ABI {
        return core::ptr::null();
    }
    #[cfg(room)]
    engine::manifold::room::warm();
    &Processor::BUILTIN
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    #[cfg_attr(windows, link(name = "ucrtbase", kind = "raw-dylib"))]
    unsafe extern "C" {
        fn abort() -> !;
    }
    unsafe { abort() }
}
