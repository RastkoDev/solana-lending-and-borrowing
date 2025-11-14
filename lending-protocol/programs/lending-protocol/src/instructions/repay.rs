use anchor_lang::prelude::*;
use anchor_spl::token::{self, Token, TokenAccount, Transfer};
use crate::state::{Market, Reserve, Obligation};
use crate::errors::LendingError;
use crate::utils::calculate_value;

#[derive(Accounts)]
pub struct Repay<'info> {
    #[account(constraint = market.is_active @ LendingError::MarketPaused)]
    pub market: Box<Account<'info, Market>>,

    #[account(
        mut,
        has_one = market @ LendingError::InvalidReserveOwner,
        constraint = !reserve.is_stale(clock.slot) @ LendingError::ReserveStale
    )]
    pub reserve: Box<Account<'info, Reserve>>,

    #[account(
        mut,
        has_one = market @ LendingError::InvalidObligation,
        has_one = owner @ LendingError::InvalidObligationOwner
    )]
    pub obligation: Box<Account<'info, Obligation>>,

    /// Reserve's liquidity vault
    #[account(
        mut,
        constraint = liquidity_vault.key() == reserve.liquidity.supply_vault @ LendingError::InvalidTokenAccount
    )]
    pub liquidity_vault: Account<'info, TokenAccount>,

    /// User's source account for repayment tokens
    #[account(
        mut,
        constraint = user_liquidity_account.mint == reserve.liquidity.mint @ LendingError::InvalidTokenAccount,
        constraint = user_liquidity_account.owner == owner.key() @ LendingError::InvalidTokenAccount
    )]
    pub user_liquidity_account: Account<'info, TokenAccount>,

    pub owner: Signer<'info>,
    pub token_program: Program<'info, Token>,
    pub clock: Sysvar<'info, Clock>,
}

pub fn handler(ctx: Context<Repay>, amount: u64) -> Result<()> {
    require!(amount > 0, LendingError::InvalidAmount);

    let reserve = &mut ctx.accounts.reserve;
    let obligation = &mut ctx.accounts.obligation;
    let clock = &ctx.accounts.clock;

    // SECURITY: Prevent flash loans - ensure no borrow/repay in same slot
    require!(
        obligation.last_update_slot != clock.slot,
        LendingError::FlashLoanNotAllowed
    );

    // Find the borrow for this reserve
    let borrow_index = obligation.find_borrow(&reserve.key())
        .ok_or(LendingError::ObligationBorrowNotFound)?;

    let borrow = &obligation.borrows[borrow_index];

    // Calculate total amount owed (principal + interest)
    let total_owed = borrow.total_owed(reserve.liquidity.cumulative_borrow_rate_bsf)?;

    // Determine actual repay amount (can't repay more than owed)
    let repay_amount = std::cmp::min(amount, total_owed);

    // Calculate how much of the principal is being repaid
    // If cumulative rate increased, we need to calculate the principal portion
    let principal_repaid = if reserve.liquidity.cumulative_borrow_rate_bsf == borrow.cumulative_borrow_rate_bsf {
        repay_amount
    } else {
        let principal_ratio = (borrow.borrowed_amount as u128)
            .checked_mul(crate::utils::math::SCALE)
            .ok_or(LendingError::MathOverflow)?
            .checked_div(total_owed as u128)
            .ok_or(LendingError::MathOverflow)?;

        ((repay_amount as u128)
            .checked_mul(principal_ratio)
            .ok_or(LendingError::MathOverflow)?
            .checked_div(crate::utils::math::SCALE)
            .ok_or(LendingError::MathOverflow)?) as u64
    };

    // Transfer tokens from user to vault
    let transfer_ctx = CpiContext::new(
        ctx.accounts.token_program.to_account_info(),
        Transfer {
            from: ctx.accounts.user_liquidity_account.to_account_info(),
            to: ctx.accounts.liquidity_vault.to_account_info(),
            authority: ctx.accounts.owner.to_account_info(),
        },
    );
    token::transfer(transfer_ctx, repay_amount)?;

    // Calculate new borrow value after repayment
    let new_borrowed_amount = borrow.borrowed_amount
        .checked_sub(principal_repaid)
        .ok_or(LendingError::MathOverflow)?;

    let new_borrow_value = if new_borrowed_amount > 0 {
        calculate_value(
            new_borrowed_amount,
            reserve.liquidity.market_price_sf,
            reserve.liquidity.mint_decimals,
        )?
    } else {
        0
    };

    // Update obligation
    let old_borrow_value = borrow.market_value_sf;

    if new_borrowed_amount == 0 {
        // Fully repaid - remove the borrow
        obligation.borrows.remove(borrow_index);
    } else {
        // Partially repaid - update the borrow
        obligation.borrows[borrow_index].borrowed_amount = new_borrowed_amount;
        obligation.borrows[borrow_index].market_value_sf = new_borrow_value;
    }

    // Update total borrowed value
    obligation.borrowed_value_sf = obligation.borrowed_value_sf
        .checked_sub(old_borrow_value)
        .ok_or(LendingError::MathOverflow)?
        .checked_add(new_borrow_value)
        .ok_or(LendingError::MathOverflow)?;

    // Update reserve state
    reserve.liquidity.available_amount = reserve.liquidity.available_amount
        .checked_add(repay_amount)
        .ok_or(LendingError::MathOverflow)?;

    reserve.liquidity.borrowed_amount = reserve.liquidity.borrowed_amount
        .checked_sub(principal_repaid)
        .ok_or(LendingError::MathOverflow)?;

    reserve.last_update_slot = clock.slot;
    reserve.last_update_ts = clock.unix_timestamp;

    obligation.last_update_slot = clock.slot;

    msg!("Repaid {} tokens (principal: {})", repay_amount, principal_repaid);
    msg!("Reserve available liquidity: {}", reserve.liquidity.available_amount);
    msg!("Reserve borrowed amount: {}", reserve.liquidity.borrowed_amount);
    msg!("Obligation borrowed value: {}", obligation.borrowed_value_sf);

    if new_borrowed_amount == 0 {
        msg!("Borrow fully repaid!");
    } else {
        msg!("Remaining borrowed amount: {}", new_borrowed_amount);
    }

    let interest_paid = repay_amount.saturating_sub(principal_repaid);

    emit!(crate::events::Repaid {
        obligation: obligation.key(),
        reserve: reserve.key(),
        user: ctx.accounts.owner.key(),
        repay_amount,
        principal_repaid,
        interest_paid,
        remaining_borrowed_value: obligation.borrowed_value_sf,
    });

    Ok(())
}
