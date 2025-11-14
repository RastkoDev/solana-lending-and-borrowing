use anchor_lang::prelude::*;
use crate::state::Market;
use crate::errors::LendingError;

#[derive(Accounts)]
pub struct PauseMarket<'info> {
    #[account(
        mut,
        has_one = owner @ LendingError::InvalidSigner,
        constraint = market.is_active @ LendingError::MarketPaused,
    )]
    pub market: Account<'info, Market>,

    pub owner: Signer<'info>,
}

pub fn handler(ctx: Context<PauseMarket>) -> Result<()> {
    let market = &mut ctx.accounts.market;

    // Pause the market
    market.is_active = false;

    msg!("Market paused by owner: {}", ctx.accounts.owner.key());

    Ok(())
}
