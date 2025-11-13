use anchor_lang::prelude::*;
use crate::state::Market;

#[derive(Accounts)]
pub struct InitializeMarket<'info> {
    #[account(
        init,
        payer = owner,
        space = Market::LEN,
        seeds = [b"market".as_ref()],
        bump
    )]
    pub market: Account<'info, Market>,

    /// CHECK: This is the market authority PDA
    #[account(
        seeds = [b"market-authority".as_ref(), market.key().as_ref()],
        bump
    )]
    pub market_authority: UncheckedAccount<'info>,

    #[account(mut)]
    pub owner: Signer<'info>,

    pub system_program: Program<'info, System>,
}

pub fn handler(
    ctx: Context<InitializeMarket>,
    quote_currency: [u8; 32],
) -> Result<()> {
    let market = &mut ctx.accounts.market;
    let market_authority_bump = ctx.bumps.market_authority;

    market.version = 1;
    market.owner = ctx.accounts.owner.key();
    market.quote_currency = quote_currency;
    market.market_authority = ctx.accounts.market_authority.key();
    market.market_authority_bump = market_authority_bump;
    market.is_active = true;

    msg!("Market initialized");
    msg!("Market: {}", market.key());
    msg!("Market Authority: {}", market.market_authority);
    msg!("Owner: {}", market.owner);

    emit!(crate::events::MarketInitialized {
        market: market.key(),
        owner: market.owner,
        market_authority: market.market_authority,
        quote_currency,
    });

    Ok(())
}
