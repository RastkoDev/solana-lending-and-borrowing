use anchor_lang::prelude::*;
use anchor_spl::token::{self, Mint, Token, TokenAccount, Burn, Transfer};
use crate::state::{Market, Reserve};
use crate::errors::LendingError;

#[derive(Accounts)]
pub struct Withdraw<'info> {
    #[account(constraint = market.is_active @ LendingError::MarketPaused)]
    pub market: Account<'info, Market>,

    #[account(
        mut,
        has_one = market @ LendingError::InvalidReserveOwner,
        constraint = !reserve.is_stale(clock.slot) @ LendingError::ReserveStale,
        constraint = reserve.config.is_active @ LendingError::ReserveDisabled
    )]
    pub reserve: Account<'info, Reserve>,

    /// User's destination liquidity account
    #[account(
        mut,
        constraint = user_liquidity_account.mint == reserve.liquidity.mint @ LendingError::InvalidTokenAccount,
        constraint = user_liquidity_account.owner == user.key() @ LendingError::InvalidTokenAccount
    )]
    pub user_liquidity_account: Account<'info, TokenAccount>,

    /// Reserve's liquidity vault
    #[account(
        mut,
        constraint = liquidity_vault.key() == reserve.liquidity.supply_vault @ LendingError::InvalidTokenAccount
    )]
    pub liquidity_vault: Account<'info, TokenAccount>,

    /// User's source collateral account (LP tokens to burn)
    #[account(
        mut,
        constraint = user_collateral_account.mint == reserve.collateral.mint @ LendingError::InvalidTokenAccount,
        constraint = user_collateral_account.owner == user.key() @ LendingError::InvalidTokenAccount
    )]
    pub user_collateral_account: Account<'info, TokenAccount>,

    /// Collateral token mint (LP tokens)
    #[account(
        mut,
        constraint = collateral_mint.key() == reserve.collateral.mint @ LendingError::InvalidTokenAccount
    )]
    pub collateral_mint: Account<'info, Mint>,

    /// CHECK: Market authority PDA
    #[account(
        seeds = [b"market-authority".as_ref(), market.key().as_ref()],
        bump = market.market_authority_bump
    )]
    pub market_authority: UncheckedAccount<'info>,

    pub user: Signer<'info>,
    pub token_program: Program<'info, Token>,
    pub clock: Sysvar<'info, Clock>,
}

pub fn handler(ctx: Context<Withdraw>, collateral_amount: u64) -> Result<()> {
    require!(collateral_amount > 0, LendingError::InvalidAmount);

    let reserve = &mut ctx.accounts.reserve;
    let clock = &ctx.accounts.clock;

    // Calculate liquidity to return
    // liquidity_amount = (collateral_amount * total_liquidity) / total_collateral
    let total_liquidity = reserve.liquidity.available_amount
        .checked_add(reserve.liquidity.borrowed_amount)
        .ok_or(LendingError::MathOverflow)?;

    // Handle case where no collateral tokens exist (should not normally happen)
    require!(
        reserve.collateral.mint_total_supply > 0,
        LendingError::InsufficientLiquidity
    );

    let liquidity_amount = (collateral_amount as u128)
        .checked_mul(total_liquidity as u128)
        .ok_or(LendingError::MathOverflow)?
        .checked_div(reserve.collateral.mint_total_supply as u128)
        .ok_or(LendingError::MathOverflow)?
        as u64;

    require!(liquidity_amount > 0, LendingError::InvalidAmount);

    // Check if reserve has enough liquidity
    require!(
        liquidity_amount <= reserve.liquidity.available_amount,
        LendingError::InsufficientLiquidity
    );

    // Burn collateral tokens from user
    let burn_ctx = CpiContext::new(
        ctx.accounts.token_program.to_account_info(),
        Burn {
            mint: ctx.accounts.collateral_mint.to_account_info(),
            from: ctx.accounts.user_collateral_account.to_account_info(),
            authority: ctx.accounts.user.to_account_info(),
        },
    );
    token::burn(burn_ctx, collateral_amount)?;

    // Transfer liquidity from vault to user
    let market_key = ctx.accounts.market.key();
    let authority_seeds = &[
        b"market-authority".as_ref(),
        market_key.as_ref(),
        &[ctx.accounts.market.market_authority_bump],
    ];
    let signer_seeds = &[&authority_seeds[..]];

    let transfer_ctx = CpiContext::new_with_signer(
        ctx.accounts.token_program.to_account_info(),
        Transfer {
            from: ctx.accounts.liquidity_vault.to_account_info(),
            to: ctx.accounts.user_liquidity_account.to_account_info(),
            authority: ctx.accounts.market_authority.to_account_info(),
        },
        signer_seeds,
    );
    token::transfer(transfer_ctx, liquidity_amount)?;

    // Update reserve state
    reserve.liquidity.available_amount = reserve.liquidity.available_amount
        .checked_sub(liquidity_amount)
        .ok_or(LendingError::MathOverflow)?;

    reserve.collateral.mint_total_supply = reserve.collateral.mint_total_supply
        .checked_sub(collateral_amount)
        .ok_or(LendingError::MathOverflow)?;

    reserve.last_update_slot = clock.slot;
    reserve.last_update_ts = clock.unix_timestamp;

    msg!("Burned {} collateral tokens", collateral_amount);
    msg!("Withdrew {} liquidity tokens", liquidity_amount);
    msg!("Reserve available liquidity: {}", reserve.liquidity.available_amount);

    let total_liquidity_after = reserve.liquidity.available_amount
        .checked_add(reserve.liquidity.borrowed_amount)
        .ok_or(LendingError::MathOverflow)?;

    emit!(crate::events::LiquidityWithdrawn {
        reserve: reserve.key(),
        user: ctx.accounts.user.key(),
        collateral_amount,
        liquidity_amount,
        total_liquidity: total_liquidity_after,
        total_collateral_supply: reserve.collateral.mint_total_supply,
    });

    Ok(())
}
