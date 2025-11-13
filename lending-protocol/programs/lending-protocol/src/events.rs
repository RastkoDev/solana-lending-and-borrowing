use anchor_lang::prelude::*;

/// Event emitted when a market is initialized
#[event]
pub struct MarketInitialized {
    pub market: Pubkey,
    pub owner: Pubkey,
    pub market_authority: Pubkey,
    pub quote_currency: [u8; 32],
}

/// Event emitted when a reserve is initialized
#[event]
pub struct ReserveInitialized {
    pub reserve: Pubkey,
    pub market: Pubkey,
    pub liquidity_mint: Pubkey,
    pub collateral_mint: Pubkey,
    pub oracle: Pubkey,
    pub optimal_utilization_rate: u16,
    pub loan_to_value_ratio: u16,
    pub liquidation_threshold: u16,
    pub liquidation_bonus: u16,
}

/// Event emitted when a reserve is refreshed
#[event]
pub struct ReserveRefreshed {
    pub reserve: Pubkey,
    pub slot: u64,
    pub cumulative_borrow_rate: u128,
    pub market_price: u128,
    pub available_amount: u64,
    pub borrowed_amount: u64,
    pub utilization_rate: u16,
    pub borrow_rate: u16,
    pub supply_rate: u16,
}

/// Event emitted when liquidity is deposited
#[event]
pub struct LiquidityDeposited {
    pub reserve: Pubkey,
    pub user: Pubkey,
    pub liquidity_amount: u64,
    pub collateral_amount: u64,
    pub total_liquidity: u64,
    pub total_collateral_supply: u64,
}

/// Event emitted when liquidity is withdrawn
#[event]
pub struct LiquidityWithdrawn {
    pub reserve: Pubkey,
    pub user: Pubkey,
    pub collateral_amount: u64,
    pub liquidity_amount: u64,
    pub total_liquidity: u64,
    pub total_collateral_supply: u64,
}

/// Event emitted when an obligation is initialized
#[event]
pub struct ObligationInitialized {
    pub obligation: Pubkey,
    pub market: Pubkey,
    pub owner: Pubkey,
}

/// Event emitted when collateral is deposited
#[event]
pub struct CollateralDeposited {
    pub obligation: Pubkey,
    pub reserve: Pubkey,
    pub user: Pubkey,
    pub amount: u64,
    pub deposited_value: u128,
    pub total_deposited_value: u128,
}

/// Event emitted when tokens are borrowed
#[event]
pub struct Borrowed {
    pub obligation: Pubkey,
    pub reserve: Pubkey,
    pub user: Pubkey,
    pub borrow_amount: u64,
    pub borrow_value: u128,
    pub total_borrowed_value: u128,
    pub cumulative_borrow_rate: u128,
    pub health_factor: u128,
}

/// Event emitted when borrowed tokens are repaid
#[event]
pub struct Repaid {
    pub obligation: Pubkey,
    pub reserve: Pubkey,
    pub user: Pubkey,
    pub repay_amount: u64,
    pub principal_repaid: u64,
    pub interest_paid: u64,
    pub remaining_borrowed_value: u128,
}

/// Event emitted when a liquidation occurs
#[event]
pub struct Liquidated {
    pub obligation: Pubkey,
    pub liquidator: Pubkey,
    pub repay_reserve: Pubkey,
    pub withdraw_reserve: Pubkey,
    pub repay_amount: u64,
    pub collateral_amount: u64,
    pub liquidation_bonus: u16,
    pub remaining_borrowed_value: u128,
    pub remaining_deposited_value: u128,
}

/// Event emitted when collateral is withdrawn from obligation
#[event]
pub struct CollateralWithdrawn {
    pub obligation: Pubkey,
    pub reserve: Pubkey,
    pub user: Pubkey,
    pub amount: u64,
    pub remaining_deposited_value: u128,
}
