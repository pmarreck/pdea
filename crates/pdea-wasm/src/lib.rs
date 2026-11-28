//! Phase-A browser module.
//!
//! One static scratch, no imports, memory exported as `memory`. The kernel
//! writes records and reads them back. Calls are not re-entrant: each
//! Web Worker holds its own instance.
//!
//! `SyncUnsafeCell` is still unstable on rustc 1.99 (issue 95439), so the
//! scratch is a `static mut`. `no_mangle` is an unsafe attribute. Both live
//! in [`ffi`], the only module allowed to use unsafe. The only unsafe block
//! builds a slice from that static.

#![no_std]
#![deny(unsafe_code)]

use pdea_core::abi::{self, Op, RECORD_LEN, SCRATCH_LEN, TEXT_CAP};

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

#[allow(unsafe_code)]
mod ffi {
    use super::*;

    static mut SCRATCH: [u8; SCRATCH_LEN] = [0; SCRATCH_LEN];

    fn with_scratch(body: impl FnOnce(&mut [u8]) -> i32) -> i32 {
        let ptr = core::ptr::addr_of_mut!(SCRATCH) as *mut u8;
        // SAFETY: `SCRATCH` is the module's only scratch and this pointer is
        // its address. The Elm kernel writes that memory from outside Rust
        // and calls one export at a time on this instance, so nothing else
        // aliases the bytes during `body`. The slice length is the static's
        // length. A wasm32 pointer is an offset into linear memory.
        unsafe { body(core::slice::from_raw_parts_mut(ptr, SCRATCH_LEN)) }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_abi_version() -> i32 {
        abi::ABI_VERSION
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_text_cap() -> i32 {
        TEXT_CAP as i32
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_record_len() -> i32 {
        RECORD_LEN as i32
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_scratch_len() -> i32 {
        SCRATCH_LEN as i32
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_scratch() -> i32 {
        core::ptr::addr_of_mut!(SCRATCH) as usize as i32
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_from_decimal(len: i32) -> i32 {
        with_scratch(|scratch| abi::call(scratch, Op::FromDecimal, len))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_from_ratio() -> i32 {
        with_scratch(|scratch| abi::call(scratch, Op::FromRatio, 0))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_add() -> i32 {
        with_scratch(|scratch| abi::call(scratch, Op::Add, 0))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_sub() -> i32 {
        with_scratch(|scratch| abi::call(scratch, Op::Sub, 0))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_mul() -> i32 {
        with_scratch(|scratch| abi::call(scratch, Op::Mul, 0))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_div() -> i32 {
        with_scratch(|scratch| abi::call(scratch, Op::Div, 0))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_add_total() -> i32 {
        with_scratch(|scratch| abi::call(scratch, Op::AddTotal, 0))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_sub_total() -> i32 {
        with_scratch(|scratch| abi::call(scratch, Op::SubTotal, 0))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_mul_total() -> i32 {
        with_scratch(|scratch| abi::call(scratch, Op::MulTotal, 0))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_div_total() -> i32 {
        with_scratch(|scratch| abi::call(scratch, Op::DivTotal, 0))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_compare() -> i32 {
        with_scratch(|scratch| abi::call(scratch, Op::Compare, 0))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_to_string() -> i32 {
        with_scratch(|scratch| abi::call(scratch, Op::ToString, 0))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_from_binary64() -> i32 {
        with_scratch(|scratch| abi::call(scratch, Op::FromBinary64, 0))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_to_binary64() -> i32 {
        with_scratch(|scratch| abi::call(scratch, Op::ToBinary64, 0))
    }

    /// Exponent width of this build. The descriptor is at OUT.
    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_profile() -> i32 {
        with_scratch(|scratch| abi::call(scratch, Op::Profile, 0))
    }

    /// 0 when the packed identities and the phase-A scratch probe hold.
    /// 1 through 4 name the packed profile that failed. 5 is the scratch probe.
    #[unsafe(no_mangle)]
    pub extern "C" fn pdea_selftest() -> i32 {
        pdea_core::selftest() as i32
    }
}
