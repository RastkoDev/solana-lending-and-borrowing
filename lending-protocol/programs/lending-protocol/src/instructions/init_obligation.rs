use anchor_lang::prelude::*;
use crate::state::{Market, Obligation};

#[derive(Accounts)]
pub struct InitObligation<'info> {
    pub market: Account<'info, Market>,

    #[account(
        init,
        payer = payer,
        space = Obligation::LEN,
        seeds = [b"obligation".as_ref(), market.key().as_ref(), owner.key().as_ref()],
        bump
    )]
    pub obligation: Account<'info, Obligation>,

    /// The obligation owner (doesn't need SOL)
    pub owner: Signer<'info>,

    /// The account that pays for initialization (needs SOL)
    #[account(mut)]
    pub payer: Signer<'info>,

    pub system_program: Program<'info, System>,
}

pub fn handler(ctx: Context<InitObligation>) -> Result<()> {
    let obligation = &mut ctx.accounts.obligation;
    let clock = Clock::get()?;

    obligation.init(
        ctx.accounts.market.key(),
        ctx.accounts.owner.key(),
        clock.slot,
    );

    msg!("Obligation initialized");
    msg!("Obligation: {}", obligation.key());
    msg!("Owner: {}", obligation.owner);
    msg!("Market: {}", obligation.market);

    emit!(crate::events::ObligationInitialized {
        obligation: obligation.key(),
        market: obligation.market,
        owner: obligation.owner,
    });

    Ok(())
}
