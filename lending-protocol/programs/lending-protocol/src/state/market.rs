use anchor_lang::prelude::*;

/// Global market state
/// This account controls the overall protocol configuration
#[account]
pub struct Market {
    /// Version of the market account
    pub version: u8,

    /// Owner authority that can update the market
    pub owner: Pubkey,

    /// Quote currency used for price calculations (typically USDC)
    pub quote_currency: [u8; 32],

    /// Market authority (PDA) used for signing
    pub market_authority: Pubkey,

    /// Bump seed for the market authority PDA
    pub market_authority_bump: u8,

    /// Flag indicating if the market is active
    pub is_active: bool,

    /// Reserved space for future upgrades
    pub _reserved: [u64; 16],
}

impl Market {
    pub const LEN: usize = 8 +  // discriminator
        1 +   // version
        32 +  // owner
        32 +  // quote_currency
        32 +  // market_authority
        1 +   // market_authority_bump
        1 +   // is_active
        128;  // reserved (16 * 8)
}
