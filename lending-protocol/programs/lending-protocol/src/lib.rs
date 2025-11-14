use anchor_lang::prelude::*;

pub mod errors;
pub mod events;
pub mod state;
pub mod instructions;
pub mod utils;

use instructions::*;
use state::ReserveConfig;

declare_id!("8DV8Npfg4rN9iEKXoGQ5Vs7z5xqFbo4wgeBuTYEGKGBR");

#[program]
pub mod lending_protocol {
    use super::*;

    /// Initialize the lending market
    pub fn initialize_market(ctx: Context<InitializeMarket>) -> Result<()> {
        instructions::initialize_market::handler(ctx)
    }

    /// Initialize a new reserve (token pool)
    pub fn initialize_reserve(
        ctx: Context<InitializeReserve>,
        config: ReserveConfig,
    ) -> Result<()> {
        instructions::initialize_reserve::handler(ctx, config)
    }

    /// Refresh reserve interest rates and oracle price
    pub fn refresh_reserve(ctx: Context<RefreshReserve>) -> Result<()> {
        instructions::refresh_reserve::handler(ctx)
    }

    /// Deposit liquidity into a reserve and receive collateral tokens
    pub fn deposit(ctx: Context<Deposit>, amount: u64) -> Result<()> {
        instructions::deposit::handler(ctx, amount)
    }

    /// Withdraw liquidity from a reserve by burning collateral tokens
    pub fn withdraw(ctx: Context<Withdraw>, collateral_amount: u64) -> Result<()> {
        instructions::withdraw::handler(ctx, collateral_amount)
    }

    /// Initialize a user's obligation account
    pub fn init_obligation(ctx: Context<InitObligation>) -> Result<()> {
        instructions::init_obligation::handler(ctx)
    }

    /// Deposit collateral tokens to an obligation
    pub fn deposit_collateral(ctx: Context<DepositCollateral>, amount: u64) -> Result<()> {
        instructions::deposit_collateral::handler(ctx, amount)
    }

    /// Borrow tokens against collateral
    pub fn borrow(ctx: Context<Borrow>, amount: u64) -> Result<()> {
        instructions::borrow::handler(ctx, amount)
    }

    /// Repay borrowed tokens
    pub fn repay(ctx: Context<Repay>, amount: u64) -> Result<()> {
        instructions::repay::handler(ctx, amount)
    }

    /// Liquidate an unhealthy obligation
    pub fn liquidate(ctx: Context<Liquidate>, repay_amount: u64) -> Result<()> {
        instructions::liquidate::handler(ctx, repay_amount)
    }

    /// Pause the market - emergency stop
    pub fn pause_market(ctx: Context<PauseMarket>) -> Result<()> {
        instructions::pause_market::handler(ctx)
    }

    /// Unpause the market - resume operations
    pub fn unpause_market(ctx: Context<UnpauseMarket>) -> Result<()> {
        instructions::unpause_market::handler(ctx)
    }
}
