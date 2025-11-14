use anchor_lang::prelude::*;
use anchor_spl::token::{self, Mint, Token, TokenAccount, MintTo, Transfer};
use crate::state::{Market, Reserve};
use crate::errors::LendingError;

#[derive(Accounts)]
pub struct Deposit<'info> {
    #[account(constraint = market.is_active @ LendingError::MarketPaused)]
    pub market: Account<'info, Market>,

    #[account(
        mut,
        has_one = market @ LendingError::InvalidReserveOwner,
        constraint = !reserve.is_stale(clock.slot) @ LendingError::ReserveStale,
        constraint = reserve.config.is_active @ LendingError::ReserveDisabled
    )]
    pub reserve: Account<'info, Reserve>,

    /// User's source liquidity account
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

    /// User's destination collateral account (where LP tokens go)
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

pub fn handler(ctx: Context<Deposit>, amount: u64) -> Result<()> {
    require!(amount > 0, LendingError::InvalidAmount);

    let reserve = &mut ctx.accounts.reserve;
    let clock = &ctx.accounts.clock;

    // Check deposit limit
    let new_total = reserve.liquidity.available_amount
        .checked_add(amount)
        .ok_or(LendingError::MathOverflow)?;

    require!(
        new_total <= reserve.config.deposit_limit,
        LendingError::DepositLimitExceeded
    );

    // Calculate collateral to mint
    // If this is the first deposit, mint 1:1
    // Otherwise: collateral_amount = (deposit_amount * total_collateral) / total_liquidity
    let collateral_amount = if reserve.collateral.mint_total_supply == 0 {
        amount
    } else {
        let total_liquidity = reserve.liquidity.available_amount
            .checked_add(reserve.liquidity.borrowed_amount)
            .ok_or(LendingError::MathOverflow)?;

        (amount as u128)
            .checked_mul(reserve.collateral.mint_total_supply as u128)
            .ok_or(LendingError::MathOverflow)?
            .checked_div(total_liquidity as u128)
            .ok_or(LendingError::MathOverflow)?
            as u64
    };

    require!(collateral_amount > 0, LendingError::InvalidAmount);

    // Transfer liquidity from user to vault
    let transfer_ctx = CpiContext::new(
        ctx.accounts.token_program.to_account_info(),
        Transfer {
            from: ctx.accounts.user_liquidity_account.to_account_info(),
            to: ctx.accounts.liquidity_vault.to_account_info(),
            authority: ctx.accounts.user.to_account_info(),
        },
    );
    token::transfer(transfer_ctx, amount)?;

    // Mint collateral tokens to user
    let market_key = ctx.accounts.market.key();
    let authority_seeds = &[
        b"market-authority".as_ref(),
        market_key.as_ref(),
        &[ctx.accounts.market.market_authority_bump],
    ];
    let signer_seeds = &[&authority_seeds[..]];

    let mint_ctx = CpiContext::new_with_signer(
        ctx.accounts.token_program.to_account_info(),
        MintTo {
            mint: ctx.accounts.collateral_mint.to_account_info(),
            to: ctx.accounts.user_collateral_account.to_account_info(),
            authority: ctx.accounts.market_authority.to_account_info(),
        },
        signer_seeds,
    );
    token::mint_to(mint_ctx, collateral_amount)?;

    // Update reserve state
    reserve.liquidity.available_amount = reserve.liquidity.available_amount
        .checked_add(amount)
        .ok_or(LendingError::MathOverflow)?;

    reserve.collateral.mint_total_supply = reserve.collateral.mint_total_supply
        .checked_add(collateral_amount)
        .ok_or(LendingError::MathOverflow)?;

    reserve.last_update_slot = clock.slot;
    reserve.last_update_ts = clock.unix_timestamp;

    msg!("Deposited {} liquidity tokens", amount);
    msg!("Minted {} collateral tokens", collateral_amount);
    msg!("Reserve available liquidity: {}", reserve.liquidity.available_amount);

    let total_liquidity = reserve.liquidity.available_amount
        .checked_add(reserve.liquidity.borrowed_amount)
        .ok_or(LendingError::MathOverflow)?;

    emit!(crate::events::LiquidityDeposited {
        reserve: reserve.key(),
        user: ctx.accounts.user.key(),
        liquidity_amount: amount,
        collateral_amount,
        total_liquidity,
        total_collateral_supply: reserve.collateral.mint_total_supply,
    });

    Ok(())
}
