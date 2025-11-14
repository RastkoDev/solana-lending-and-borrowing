use anchor_lang::prelude::*;

/// Global market state
/// This account controls the overall protocol configuration
#[account]
pub struct Market {
    /// Owner authority that can update the market
    pub owner: Pubkey,

    /// Market authority (PDA) used for signing
    pub market_authority: Pubkey,

    /// Bump seed for the market authority PDA
    pub market_authority_bump: u8,

    /// Flag indicating if the market is active
    pub is_active: bool,
}

impl Market {
    pub const LEN: usize = 8 +  // discriminator
        32 +  // owner
        32 +  // market_authority
        1 +   // market_authority_bump
        1;    // is_active
}
