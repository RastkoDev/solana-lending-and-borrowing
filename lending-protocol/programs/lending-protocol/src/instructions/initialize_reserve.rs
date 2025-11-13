use anchor_lang::prelude::*;
use anchor_spl::token::{Mint, Token, TokenAccount};
use crate::state::{Market, Reserve, ReserveConfig, ReserveLiquidity, ReserveCollateral};
use crate::errors::LendingError;

#[derive(Accounts)]
#[instruction(config: ReserveConfig)]
pub struct InitializeReserve<'info> {
    #[account(
        mut,
        has_one = owner @ LendingError::InvalidMarketOwner,
        constraint = market.is_active @ LendingError::ReserveDisabled
    )]
    pub market: Box<Account<'info, Market>>,

    #[account(
        init,
        payer = owner,
        space = Reserve::LEN,
        seeds = [b"reserve".as_ref(), market.key().as_ref(), liquidity_mint.key().as_ref()],
        bump
    )]
    pub reserve: Box<Account<'info, Reserve>>,

    /// The SPL Token mint for the reserve liquidity
    pub liquidity_mint: Box<Account<'info, Mint>>,

    /// The SPL Token account to hold reserve liquidity
    #[account(
        init,
        payer = owner,
        seeds = [b"liquidity-vault".as_ref(), reserve.key().as_ref()],
        bump,
        token::mint = liquidity_mint,
        token::authority = market_authority
    )]
    pub liquidity_vault: Box<Account<'info, TokenAccount>>,

    /// The collateral token mint (LP tokens)
    #[account(
        init,
        payer = owner,
        seeds = [b"collateral-mint".as_ref(), reserve.key().as_ref()],
        bump,
        mint::decimals = liquidity_mint.decimals,
        mint::authority = market_authority
    )]
    pub collateral_mint: Box<Account<'info, Mint>>,

    /// The SPL Token account to hold collateral tokens
    #[account(
        init,
        payer = owner,
        seeds = [b"collateral-vault".as_ref(), reserve.key().as_ref()],
        bump,
        token::mint = collateral_mint,
        token::authority = market_authority
    )]
    pub collateral_vault: Box<Account<'info, TokenAccount>>,

    /// CHECK: This is the market authority PDA
    #[account(
        seeds = [b"market-authority".as_ref(), market.key().as_ref()],
        bump = market.market_authority_bump
    )]
    pub market_authority: UncheckedAccount<'info>,

    /// CHECK: Pyth oracle price feed account
    pub oracle: UncheckedAccount<'info>,

    #[account(mut)]
    pub owner: Signer<'info>,

    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,
}

pub fn handler(
    ctx: Context<InitializeReserve>,
    config: ReserveConfig,
) -> Result<()> {
    let reserve = &mut ctx.accounts.reserve;
    let clock = Clock::get()?;

    // Validate configuration
    require!(
        config.optimal_utilization_rate <= 10000,
        LendingError::InvalidReserveConfig
    );
    require!(
        config.loan_to_value_ratio <= config.liquidation_threshold,
        LendingError::InvalidReserveConfig
    );
    require!(
        config.liquidation_threshold <= 10000,
        LendingError::InvalidReserveConfig
    );
    require!(
        config.liquidation_bonus <= 5000, // Max 50% bonus
        LendingError::InvalidReserveConfig
    );
    require!(
        config.protocol_fee <= 5000, // Max 50% fee
        LendingError::InvalidReserveConfig
    );

    // Initialize reserve
    reserve.version = 1;
    reserve.last_update_slot = clock.slot;
    reserve.last_update_ts = clock.unix_timestamp;
    reserve.market = ctx.accounts.market.key();

    // Initialize liquidity
    reserve.liquidity = ReserveLiquidity {
        mint: ctx.accounts.liquidity_mint.key(),
        mint_decimals: ctx.accounts.liquidity_mint.decimals,
        supply_vault: ctx.accounts.liquidity_vault.key(),
        available_amount: 0,
        borrowed_amount: 0,
        cumulative_borrow_rate_bsf: crate::utils::math::SCALE, // Start at 1.0
        market_price_sf: 0,
        market_price_last_updated_ts: 0,
    };

    // Initialize collateral
    reserve.collateral = ReserveCollateral {
        mint: ctx.accounts.collateral_mint.key(),
        mint_total_supply: 0,
        supply_vault: ctx.accounts.collateral_vault.key(),
    };

    // Set configuration
    reserve.config = config;

    // Set oracle
    reserve.oracle = ctx.accounts.oracle.key();

    msg!("Reserve initialized");
    msg!("Reserve: {}", reserve.key());
    msg!("Liquidity mint: {}", reserve.liquidity.mint);
    msg!("Collateral mint: {}", reserve.collateral.mint);
    msg!("Oracle: {}", reserve.oracle);

    emit!(crate::events::ReserveInitialized {
        reserve: reserve.key(),
        market: reserve.market,
        liquidity_mint: reserve.liquidity.mint,
        collateral_mint: reserve.collateral.mint,
        oracle: reserve.oracle,
        optimal_utilization_rate: reserve.config.optimal_utilization_rate,
        loan_to_value_ratio: reserve.config.loan_to_value_ratio,
        liquidation_threshold: reserve.config.liquidation_threshold,
        liquidation_bonus: reserve.config.liquidation_bonus,
    });

    Ok(())
}
