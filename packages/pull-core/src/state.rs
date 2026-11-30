//! Account layouts. Every struct has alignment 1: fields are little-endian
//! byte arrays decoded on access, so a struct overlays raw account bytes.
//! Every account starts with a tag naming its type, so one account can never
//! be read as another. Callers validate owner, length and tag before taking views.

use crate::constants::*;
use pinocchio::pubkey::Pubkey;

/// A view of `T` over account bytes.
///
/// # Safety
/// `bytes` holds at least `size_of::<T>()` bytes, and `T` is one of the
/// layouts below: `repr(C)` with alignment 1.
#[inline(always)]
pub unsafe fn overlay<T>(bytes: &mut [u8]) -> &mut T {
    &mut *(bytes.as_mut_ptr() as *mut T)
}

/// An authority's profile. Its mandates are numbered from 1 as they are
/// created; `mandates` is the last number used, and every mandate numbered
/// `stale` or less is invalid. It is never closed: a profile opened again
/// would count from zero and bring old mandates back.
#[repr(C)]
pub struct Profile {
    pub tag: u8,
    pub authority: Pubkey,
    mandates: [u8; 8],
    stale: [u8; 8],
}

impl Profile {
    pub fn mandates(&self) -> u64 {
        u64::from_le_bytes(self.mandates)
    }
    pub fn set_mandates(&mut self, v: u64) {
        self.mandates = v.to_le_bytes();
    }
    pub fn stale(&self) -> u64 {
        u64::from_le_bytes(self.stale)
    }
    pub fn set_stale(&mut self, v: u64) {
        self.stale = v.to_le_bytes();
    }
}

/// A mandate: who it is from, then how much of the limit is used, then its
/// terms. `consumed` and `window` are the only bytes `Pull` writes.
#[repr(C)]
pub struct Mandate {
    pub tag: u8,
    /// Signed `Create`; must own the account the terms take from.
    pub authority: Pubkey,
    /// Paid the rent; refunded by `Close`.
    pub payer: Pubkey,
    /// Its number among the authority's mandates.
    index: [u8; 8],
    /// What the limit has used in `window`.
    consumed: [u8; 8],
    /// The window `consumed` counts: windows of the period from `not_before`,
    /// or always 0 for a limit in total.
    window: [u8; 8],
}

impl Mandate {
    pub fn index(&self) -> u64 {
        u64::from_le_bytes(self.index)
    }
    pub fn set_index(&mut self, v: u64) {
        self.index = v.to_le_bytes();
    }
    pub fn consumed(&self) -> u64 {
        u64::from_le_bytes(self.consumed)
    }
    pub fn window(&self) -> u64 {
        u64::from_le_bytes(self.window)
    }
    /// Record `consumed` as what the limit has used in `window`.
    pub fn record(&mut self, window: u64, consumed: u64) {
        self.window = window.to_le_bytes();
        self.consumed = consumed.to_le_bytes();
    }

    /// What the limit has used in `window`: a new window starts with nothing used.
    pub fn spent(&self, window: u64) -> u64 {
        if window == self.window() {
            self.consumed()
        } else {
            0
        }
    }
}

const _: () = {
    assert!(core::mem::size_of::<Mandate>() == MANDATE_LEN);
    assert!(core::mem::size_of::<Profile>() == PROFILE_LEN);
};
