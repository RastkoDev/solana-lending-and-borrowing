use anchor_lang::prelude::*;
use anchor_spl::token::{self, Token, TokenAccount, Transfer};
use crate::state::{Market, Reserve, Obligation};
use crate::errors::LendingError;
use crate::utils::Decimal;

#[derive(Accounts)]
pub struct Liquidate<'info> {
    #[account(constraint = market.is_active @ LendingError::MarketPaused)]
    pub market: Box<Account<'info, Market>>,

    /// Reserve being repaid (debt)
    #[account(
        mut,
        has_one = market @ LendingError::InvalidReserveOwner,
        constraint = !repay_reserve.is_stale(clock.slot) @ LendingError::ReserveStale
    )]
    pub repay_reserve: Box<Account<'info, Reserve>>,

    /// Reserve being withdrawn (collateral)
    #[account(
        mut,
        has_one = market @ LendingError::InvalidReserveOwner,
        constraint = !withdraw_reserve.is_stale(clock.slot) @ LendingError::ReserveStale
    )]
    pub withdraw_reserve: Box<Account<'info, Reserve>>,

    /// Obligation being liquidated
    #[account(
        mut,
        has_one = market @ LendingError::InvalidObligation
    )]
    pub obligation: Box<Account<'info, Obligation>>,

    /// Repay reserve's liquidity vault
    #[account(
        mut,
        constraint = repay_liquidity_vault.key() == repay_reserve.liquidity.supply_vault @ LendingError::InvalidTokenAccount
    )]
    pub repay_liquidity_vault: Box<Account<'info, TokenAccount>>,

    /// Withdraw reserve's collateral vault
    #[account(
        mut,
        constraint = withdraw_collateral_vault.key() == withdraw_reserve.collateral.supply_vault @ LendingError::InvalidTokenAccount
    )]
    pub withdraw_collateral_vault: Box<Account<'info, TokenAccount>>,

    /// Liquidator's source account for repayment
    #[account(
        mut,
        constraint = liquidator_repay_account.mint == repay_reserve.liquidity.mint @ LendingError::InvalidTokenAccount,
        constraint = liquidator_repay_account.owner == liquidator.key() @ LendingError::InvalidTokenAccount
    )]
    pub liquidator_repay_account: Box<Account<'info, TokenAccount>>,

    /// Liquidator's destination account for collateral
    #[account(
        mut,
        constraint = liquidator_collateral_account.mint == withdraw_reserve.collateral.mint @ LendingError::InvalidTokenAccount,
        constraint = liquidator_collateral_account.owner == liquidator.key() @ LendingError::InvalidTokenAccount
    )]
    pub liquidator_collateral_account: Box<Account<'info, TokenAccount>>,

    /// CHECK: Market authority PDA
    #[account(
        seeds = [b"market-authority".as_ref(), market.key().as_ref()],
        bump = market.market_authority_bump
    )]
    pub market_authority: UncheckedAccount<'info>,

    pub liquidator: Signer<'info>,
    pub token_program: Program<'info, Token>,
    pub clock: Sysvar<'info, Clock>,
}

pub fn handler(ctx: Context<Liquidate>, repay_amount: u64) -> Result<()> {
    require!(repay_amount > 0, LendingError::InvalidLiquidationAmount);

    let obligation = &mut ctx.accounts.obligation;
    let repay_reserve = &mut ctx.accounts.repay_reserve;
    let withdraw_reserve = &mut ctx.accounts.withdraw_reserve;
    let clock = &ctx.accounts.clock;

    // Calculate weighted collateral value for health check
    let mut weighted_collateral_value = 0u128;
    for deposit in &obligation.deposits {
        let deposit_weighted = deposit.market_value_sf
            .checked_mul(withdraw_reserve.config.liquidation_threshold as u128)
            .ok_or(LendingError::MathOverflow)?
            .checked_div(10000)
            .ok_or(LendingError::MathOverflow)?;

        weighted_collateral_value = weighted_collateral_value
            .checked_add(deposit_weighted)
            .ok_or(LendingError::MathOverflow)?;
    }

    // Check if obligation can be liquidated
    require!(
        obligation.is_liquidatable(weighted_collateral_value)?,
        LendingError::ObligationHealthy
    );

    // Find the borrow being repaid
    let repay_borrow_index = obligation.find_borrow(&repay_reserve.key())
        .ok_or(LendingError::ObligationBorrowNotFound)?;

    let repay_borrow = &obligation.borrows[repay_borrow_index];

    // Calculate total owed including interest
    let total_owed = repay_borrow.total_owed(repay_reserve.liquidity.cumulative_borrow_rate_bsf)?;

    // Can't repay more than owed
    let actual_repay_amount = std::cmp::min(repay_amount, total_owed);

    // Calculate the value of repayment in quote currency
    let repay_value = Decimal::from_amount(
        actual_repay_amount,
        repay_reserve.liquidity.mint_decimals,
    )?
    .mul(&Decimal::from_scaled(repay_reserve.liquidity.market_price_sf))?;

    // Calculate collateral to seize including liquidation bonus
    // collateral_value = repay_value * (1 + liquidation_bonus)
    let bonus_multiplier = 10000u128
        .checked_add(withdraw_reserve.config.liquidation_bonus as u128)
        .ok_or(LendingError::MathOverflow)?;

    let collateral_value = repay_value.mul_bps(bonus_multiplier as u16)?;

    // Convert collateral value to collateral token amount
    let collateral_price = Decimal::from_scaled(withdraw_reserve.liquidity.market_price_sf);
    let collateral_amount_decimal = collateral_value.div(&collateral_price)?;
    let collateral_amount = collateral_amount_decimal.to_amount(withdraw_reserve.liquidity.mint_decimals)?;

    // Find the deposit being withdrawn
    let withdraw_deposit_index = obligation.find_deposit(&withdraw_reserve.key())
        .ok_or(LendingError::ObligationDepositNotFound)?;

    let withdraw_deposited_amount = obligation.deposits[withdraw_deposit_index].deposited_amount;

    // Check if there's enough collateral
    require!(
        collateral_amount <= withdraw_deposited_amount,
        LendingError::InsufficientCollateral
    );

    // Transfer repayment from liquidator to reserve
    let transfer_repay_ctx = CpiContext::new(
        ctx.accounts.token_program.to_account_info(),
        Transfer {
            from: ctx.accounts.liquidator_repay_account.to_account_info(),
            to: ctx.accounts.repay_liquidity_vault.to_account_info(),
            authority: ctx.accounts.liquidator.to_account_info(),
        },
    );
    token::transfer(transfer_repay_ctx, actual_repay_amount)?;

    // Transfer collateral from vault to liquidator
    let market_key = ctx.accounts.market.key();
    let authority_seeds = &[
        b"market-authority".as_ref(),
        market_key.as_ref(),
        &[ctx.accounts.market.market_authority_bump],
    ];
    let signer_seeds = &[&authority_seeds[..]];

    let transfer_collateral_ctx = CpiContext::new_with_signer(
        ctx.accounts.token_program.to_account_info(),
        Transfer {
            from: ctx.accounts.withdraw_collateral_vault.to_account_info(),
            to: ctx.accounts.liquidator_collateral_account.to_account_info(),
            authority: ctx.accounts.market_authority.to_account_info(),
        },
        signer_seeds,
    );
    token::transfer(transfer_collateral_ctx, collateral_amount)?;

    // Update repay reserve
    let principal_repaid = if repay_reserve.liquidity.cumulative_borrow_rate_bsf == repay_borrow.cumulative_borrow_rate_bsf {
        actual_repay_amount
    } else {
        let principal_ratio = (repay_borrow.borrowed_amount as u128)
            .checked_mul(crate::utils::math::SCALE)
            .ok_or(LendingError::MathOverflow)?
            .checked_div(total_owed as u128)
            .ok_or(LendingError::MathOverflow)?;

        ((actual_repay_amount as u128)
            .checked_mul(principal_ratio)
            .ok_or(LendingError::MathOverflow)?
            .checked_div(crate::utils::math::SCALE)
            .ok_or(LendingError::MathOverflow)?) as u64
    };

    repay_reserve.liquidity.available_amount = repay_reserve.liquidity.available_amount
        .checked_add(actual_repay_amount)
        .ok_or(LendingError::MathOverflow)?;

    repay_reserve.liquidity.borrowed_amount = repay_reserve.liquidity.borrowed_amount
        .checked_sub(principal_repaid)
        .ok_or(LendingError::MathOverflow)?;

    // Update withdraw reserve
    withdraw_reserve.collateral.mint_total_supply = withdraw_reserve.collateral.mint_total_supply
        .checked_sub(collateral_amount)
        .ok_or(LendingError::MathOverflow)?;

    // Update obligation borrows
    let new_borrowed = repay_borrow.borrowed_amount
        .checked_sub(principal_repaid)
        .ok_or(LendingError::MathOverflow)?;

    if new_borrowed == 0 {
        obligation.borrows.remove(repay_borrow_index);
    } else {
        obligation.borrows[repay_borrow_index].borrowed_amount = new_borrowed;
    }

    // Update obligation deposits
    let new_deposited = withdraw_deposited_amount
        .checked_sub(collateral_amount)
        .ok_or(LendingError::MathOverflow)?;

    if new_deposited == 0 {
        obligation.deposits.remove(withdraw_deposit_index);
    } else {
        obligation.deposits[withdraw_deposit_index].deposited_amount = new_deposited;
    }

    // Recalculate obligation values
    obligation.borrowed_value_sf = obligation.borrowed_value_sf
        .checked_sub(repay_value.value)
        .ok_or(LendingError::MathOverflow)?;

    obligation.deposited_value_sf = obligation.deposited_value_sf
        .checked_sub(collateral_value.value)
        .ok_or(LendingError::MathOverflow)?;

    repay_reserve.last_update_slot = clock.slot;
    repay_reserve.last_update_ts = clock.unix_timestamp;
    withdraw_reserve.last_update_slot = clock.slot;
    withdraw_reserve.last_update_ts = clock.unix_timestamp;
    obligation.last_update_slot = clock.slot;

    msg!("Liquidation executed");
    msg!("Repaid: {} tokens", actual_repay_amount);
    msg!("Seized collateral: {} tokens", collateral_amount);
    msg!("Liquidation bonus: {}%", withdraw_reserve.config.liquidation_bonus as f64 / 100.0);

    emit!(crate::events::Liquidated {
        obligation: obligation.key(),
        liquidator: ctx.accounts.liquidator.key(),
        repay_reserve: repay_reserve.key(),
        withdraw_reserve: withdraw_reserve.key(),
        repay_amount: actual_repay_amount,
        collateral_amount,
        liquidation_bonus: withdraw_reserve.config.liquidation_bonus,
        remaining_borrowed_value: obligation.borrowed_value_sf,
        remaining_deposited_value: obligation.deposited_value_sf,
    });

    Ok(())
}
