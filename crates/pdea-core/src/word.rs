//! Machine word that holds one packed exact value.
//!
//! Only `u64` and `u128` are words. The trait is sealed so a caller cannot
//! claim some other type has 64 or 128 bits.

mod sealed {
    pub trait Sealed {}
    impl Sealed for u64 {}
    impl Sealed for u128 {}
}

pub trait Word: Copy + Eq + core::fmt::Debug + sealed::Sealed {
    const BITS: u32;

    fn zero() -> Self;
    fn bit(self, index: u32) -> bool;
    fn extract(self, shift: u32, width: u32) -> u128;
    fn insert(self, shift: u32, width: u32, value: u128) -> Self;
}

impl Word for u64 {
    const BITS: u32 = 64;

    fn zero() -> Self {
        0
    }

    fn bit(self, index: u32) -> bool {
        debug_assert!(index < Self::BITS);
        (self >> index) & 1 == 1
    }

    fn extract(self, shift: u32, width: u32) -> u128 {
        if width == 0 {
            return 0;
        }
        debug_assert!(width < 64);
        debug_assert!(shift.saturating_add(width) <= Self::BITS);
        let mask = (1u64 << width) - 1;
        u128::from((self >> shift) & mask)
    }

    fn insert(self, shift: u32, width: u32, value: u128) -> Self {
        if width == 0 {
            return self;
        }
        debug_assert!(width < 64);
        debug_assert!(shift.saturating_add(width) <= Self::BITS);
        debug_assert!(value < 1u128 << width);
        let mask = (1u64 << width) - 1;
        (self & !(mask << shift)) | ((value as u64) << shift)
    }
}

impl Word for u128 {
    const BITS: u32 = 128;

    fn zero() -> Self {
        0
    }

    fn bit(self, index: u32) -> bool {
        debug_assert!(index < Self::BITS);
        (self >> index) & 1 == 1
    }

    fn extract(self, shift: u32, width: u32) -> u128 {
        if width == 0 {
            return 0;
        }
        debug_assert!(width <= 128);
        debug_assert!(shift.saturating_add(width) <= Self::BITS);
        let shifted = if shift == 0 { self } else { self >> shift };
        if width >= 128 {
            shifted
        } else {
            shifted & ((1u128 << width) - 1)
        }
    }

    fn insert(self, shift: u32, width: u32, value: u128) -> Self {
        if width == 0 {
            return self;
        }
        debug_assert!(width <= 128);
        debug_assert!(shift.saturating_add(width) <= Self::BITS);
        if width >= 128 {
            return value;
        }
        debug_assert!(value < 1u128 << width);
        let mask = (1u128 << width) - 1;
        (self & !(mask << shift)) | ((value & mask) << shift)
    }
}
