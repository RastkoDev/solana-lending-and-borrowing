use anchor_lang::prelude::*;
use crate::state::Market;
use crate::errors::LendingError;

#[derive(Accounts)]
pub struct UnpauseMarket<'info> {
    #[account(
        mut,
        has_one = owner @ LendingError::InvalidSigner,
    )]
    pub market: Account<'info, Market>,

    pub owner: Signer<'info>,
}

pub fn handler(ctx: Context<UnpauseMarket>) -> Result<()> {
    let market = &mut ctx.accounts.market;

    // Unpause the market
    market.is_active = true;

    msg!("Market unpaused by owner: {}", ctx.accounts.owner.key());

    Ok(())
}
