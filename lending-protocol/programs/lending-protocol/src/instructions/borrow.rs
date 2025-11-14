use anchor_lang::prelude::*;
use anchor_spl::token::{self, Token, TokenAccount, Transfer};
use crate::state::{Market, Reserve, Obligation};
use crate::errors::LendingError;
use crate::utils::calculate_value;

#[derive(Accounts)]
pub struct Borrow<'info> {
    #[account(constraint = market.is_active @ LendingError::MarketPaused)]
    pub market: Box<Account<'info, Market>>,

    #[account(
        mut,
        has_one = market @ LendingError::InvalidReserveOwner,
        constraint = !reserve.is_stale(clock.slot) @ LendingError::ReserveStale,
        constraint = reserve.config.is_active @ LendingError::ReserveDisabled
    )]
    pub reserve: Box<Account<'info, Reserve>>,

    #[account(
        mut,
        has_one = market @ LendingError::InvalidObligation,
        has_one = owner @ LendingError::InvalidObligationOwner,
        constraint = !obligation.is_stale(clock.slot) @ LendingError::ReserveStale
    )]
    pub obligation: Box<Account<'info, Obligation>>,

    /// Reserve's liquidity vault
    #[account(
        mut,
        constraint = liquidity_vault.key() == reserve.liquidity.supply_vault @ LendingError::InvalidTokenAccount
    )]
    pub liquidity_vault: Account<'info, TokenAccount>,

    /// User's destination account for borrowed tokens
    #[account(
        mut,
        constraint = user_liquidity_account.mint == reserve.liquidity.mint @ LendingError::InvalidTokenAccount,
        constraint = user_liquidity_account.owner == owner.key() @ LendingError::InvalidTokenAccount
    )]
    pub user_liquidity_account: Account<'info, TokenAccount>,

    /// CHECK: Market authority PDA
    #[account(
        seeds = [b"market-authority".as_ref(), market.key().as_ref()],
        bump = market.market_authority_bump
    )]
    pub market_authority: UncheckedAccount<'info>,

    pub owner: Signer<'info>,
    pub token_program: Program<'info, Token>,
    pub clock: Sysvar<'info, Clock>,
}

pub fn handler(ctx: Context<Borrow>, amount: u64) -> Result<()> {
    require!(amount > 0, LendingError::InvalidAmount);

    let reserve = &mut ctx.accounts.reserve;
    let obligation = &mut ctx.accounts.obligation;
    let clock = &ctx.accounts.clock;

    // SECURITY: Prevent flash loans - ensure no borrow/repay in same slot
    require!(
        obligation.last_update_slot != clock.slot,
        LendingError::FlashLoanNotAllowed
    );

    // Check if reserve has enough liquidity
    require!(
        amount <= reserve.liquidity.available_amount,
        LendingError::InsufficientLiquidity
    );

    // Check borrow limit
    let new_borrowed = reserve.liquidity.borrowed_amount
        .checked_add(amount)
        .ok_or(LendingError::MathOverflow)?;

    require!(
        new_borrowed <= reserve.config.borrow_limit,
        LendingError::BorrowLimitExceeded
    );

    // Calculate borrow value
    let borrow_value = calculate_value(
        amount,
        reserve.liquidity.market_price_sf,
        reserve.liquidity.mint_decimals,
    )?;

    // Add or update borrow in obligation
    obligation.add_or_update_borrow(
        reserve.key(),
        amount,
        reserve.liquidity.cumulative_borrow_rate_bsf,
        borrow_value,
    )?;

    // Update total borrowed value
    obligation.borrowed_value_sf = obligation.borrowed_value_sf
        .checked_add(borrow_value)
        .ok_or(LendingError::MathOverflow)?;

    // Calculate weighted collateral value (collateral * LTV ratio)
    let weighted_collateral_value = obligation.deposited_value_sf
        .checked_mul(reserve.config.loan_to_value_ratio as u128)
        .ok_or(LendingError::MathOverflow)?
        .checked_div(10000)
        .ok_or(LendingError::MathOverflow)?;

    // Check if obligation is still healthy after borrow
    require!(
        obligation.is_healthy(weighted_collateral_value)?,
        LendingError::InsufficientCollateral
    );

    // Transfer tokens from vault to user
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
    token::transfer(transfer_ctx, amount)?;

    // Update reserve state
    reserve.liquidity.available_amount = reserve.liquidity.available_amount
        .checked_sub(amount)
        .ok_or(LendingError::MathOverflow)?;

    reserve.liquidity.borrowed_amount = reserve.liquidity.borrowed_amount
        .checked_add(amount)
        .ok_or(LendingError::MathOverflow)?;

    reserve.last_update_slot = clock.slot;
    reserve.last_update_ts = clock.unix_timestamp;

    obligation.last_update_slot = clock.slot;

    msg!("Borrowed {} tokens", amount);
    msg!("Reserve available liquidity: {}", reserve.liquidity.available_amount);
    msg!("Reserve borrowed amount: {}", reserve.liquidity.borrowed_amount);
    msg!("Obligation borrowed value: {}", obligation.borrowed_value_sf);
    msg!("Obligation deposited value: {}", obligation.deposited_value_sf);

    let health = obligation.calculate_health_factor(weighted_collateral_value)?;
    msg!("Health factor: {}%", health as f64 / 100.0);

    emit!(crate::events::Borrowed {
        obligation: obligation.key(),
        reserve: reserve.key(),
        user: ctx.accounts.owner.key(),
        borrow_amount: amount,
        borrow_value,
        total_borrowed_value: obligation.borrowed_value_sf,
        cumulative_borrow_rate: reserve.liquidity.cumulative_borrow_rate_bsf,
        health_factor: health,
    });

    Ok(())
}
