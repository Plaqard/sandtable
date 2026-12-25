//! Randomness without a shared generator.
//!
//! Each decision hashes (seed, frame, cell, purpose). A cell therefore gets the
//! same roll whether or not its neighbours were simulated, which is what lets
//! a world with sleeping chunks match a fully simulated one exactly.

/// 32-bit avalanche mix (the finaliser used by MurmurHash3).
pub(crate) fn mix(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^ (h >> 16)
}

pub(crate) fn hash(key: u32, index: u32, salt: u32) -> u32 {
    mix(mix(key ^ index.wrapping_mul(0x9e37_79b1)).wrapping_add(salt.wrapping_mul(0x632b_e5ab)))
}
