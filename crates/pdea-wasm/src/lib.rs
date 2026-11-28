//! Browser module for the packing experiment.
//!
//! The exports are a smoke ABI, not the versioned length-delimited boundary
//! in the specification. `pdea_selftest` runs the same identities as the
//! native tests and returns 0 when they hold.

#![no_std]

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

/// Experiment ABI version. This is not a commitment to keep the exports.
#[no_mangle]
pub extern "C" fn pdea_abi_version() -> u32 {
    0x0000_0001
}

/// 0 when the packed identities hold on this target. Otherwise the 1-based
/// profile step that failed.
#[no_mangle]
pub extern "C" fn pdea_selftest() -> u32 {
    pdea_core::selftest()
}
