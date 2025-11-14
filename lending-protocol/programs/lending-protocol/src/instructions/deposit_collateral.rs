use anchor_lang::prelude::*;
use anchor_spl::token::{self, Token, TokenAccount, Transfer};
use crate::state::{Market, Reserve, Obligation};
use crate::errors::LendingError;
use crate::utils::calculate_value;

#[derive(Accounts)]
pub struct DepositCollateral<'info> {
    #[account(constraint = market.is_active @ LendingError::MarketPaused)]
    pub market: Account<'info, Market>,

    #[account(
        mut,
        has_one = market @ LendingError::InvalidReserveOwner,
        constraint = !reserve.is_stale(clock.slot) @ LendingError::ReserveStale,
        constraint = reserve.config.is_active @ LendingError::ReserveDisabled
    )]
    pub reserve: Account<'info, Reserve>,

    #[account(
        mut,
        has_one = market @ LendingError::InvalidObligation,
        has_one = owner @ LendingError::InvalidObligationOwner
    )]
    pub obligation: Account<'info, Obligation>,

    /// User's source collateral account (LP tokens)
    #[account(
        mut,
        constraint = user_collateral_account.mint == reserve.collateral.mint @ LendingError::InvalidTokenAccount,
        constraint = user_collateral_account.owner == owner.key() @ LendingError::InvalidTokenAccount
    )]
    pub user_collateral_account: Account<'info, TokenAccount>,

    /// Reserve's collateral vault
    #[account(
        mut,
        constraint = collateral_vault.key() == reserve.collateral.supply_vault @ LendingError::InvalidTokenAccount
    )]
    pub collateral_vault: Account<'info, TokenAccount>,

    pub owner: Signer<'info>,
    pub token_program: Program<'info, Token>,
    pub clock: Sysvar<'info, Clock>,
}

pub fn handler(ctx: Context<DepositCollateral>, amount: u64) -> Result<()> {
    require!(amount > 0, LendingError::InvalidAmount);

    let reserve = &mut ctx.accounts.reserve;
    let obligation = &mut ctx.accounts.obligation;
    let clock = &ctx.accounts.clock;

    // Transfer collateral from user to vault
    let transfer_ctx = CpiContext::new(
        ctx.accounts.token_program.to_account_info(),
        Transfer {
            from: ctx.accounts.user_collateral_account.to_account_info(),
            to: ctx.accounts.collateral_vault.to_account_info(),
            authority: ctx.accounts.owner.to_account_info(),
        },
    );
    token::transfer(transfer_ctx, amount)?;

    // Calculate collateral value
    // collateral value = (collateral_amount * total_liquidity * price) / total_collateral
    let total_liquidity = reserve.liquidity.available_amount
        .checked_add(reserve.liquidity.borrowed_amount)
        .ok_or(LendingError::MathOverflow)?;

    let liquidity_equivalent = if reserve.collateral.mint_total_supply > 0 {
        (amount as u128)
            .checked_mul(total_liquidity as u128)
            .ok_or(LendingError::MathOverflow)?
            .checked_div(reserve.collateral.mint_total_supply as u128)
            .ok_or(LendingError::MathOverflow)?
            as u64
    } else {
        amount
    };

    let deposit_value = calculate_value(
        liquidity_equivalent,
        reserve.liquidity.market_price_sf,
        reserve.liquidity.mint_decimals,
    )?;

    // Add or update deposit in obligation
    obligation.add_or_update_deposit(
        reserve.key(),
        amount,
        deposit_value,
    )?;

    // Update total deposited value
    obligation.deposited_value_sf = obligation.deposited_value_sf
        .checked_add(deposit_value)
        .ok_or(LendingError::MathOverflow)?;

    obligation.last_update_slot = clock.slot;

    msg!("Deposited {} collateral tokens", amount);
    msg!("Collateral value: {}", deposit_value);
    msg!("Total deposited value: {}", obligation.deposited_value_sf);
    msg!("Total borrowed value: {}", obligation.borrowed_value_sf);

    emit!(crate::events::CollateralDeposited {
        obligation: obligation.key(),
        reserve: reserve.key(),
        user: ctx.accounts.owner.key(),
        amount,
        deposited_value: deposit_value,
        total_deposited_value: obligation.deposited_value_sf,
    });

    Ok(())
}
