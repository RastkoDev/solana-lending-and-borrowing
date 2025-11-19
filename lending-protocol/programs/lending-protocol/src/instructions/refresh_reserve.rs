use anchor_lang::prelude::*;
use crate::state::Reserve;
use crate::utils::{get_oracle_price, calculate_cumulative_rate};

#[derive(Accounts)]
pub struct RefreshReserve<'info> {
    #[account(mut)]
    pub reserve: Account<'info, Reserve>,

    /// CHECK: Oracle account - can be Pyth, mock oracle, or any price feed
    /// Validated in get_oracle_price() utility function
    pub oracle: UncheckedAccount<'info>,
}

pub fn handler(ctx: Context<RefreshReserve>) -> Result<()> {
    let reserve = &mut ctx.accounts.reserve;
    let clock = Clock::get()?;

    // Get price from oracle
    let price_sf = get_oracle_price(&ctx.accounts.oracle.to_account_info(), &clock)?;

    // Calculate time elapsed since last update
    let time_elapsed = clock.unix_timestamp
        .saturating_sub(reserve.last_update_ts);

    // Update cumulative borrow rate if time has passed
    if time_elapsed > 0 {
        let current_borrow_rate = reserve.current_borrow_rate()?;

        let new_cumulative_rate = calculate_cumulative_rate(
            reserve.liquidity.cumulative_borrow_rate_bsf,
            current_borrow_rate,
            time_elapsed,
        )?;

        reserve.liquidity.cumulative_borrow_rate_bsf = new_cumulative_rate;

        msg!("Cumulative borrow rate updated: {} -> {}",
            reserve.liquidity.cumulative_borrow_rate_bsf,
            new_cumulative_rate
        );
    }

    // Update price
    reserve.liquidity.market_price_sf = price_sf;
    reserve.liquidity.market_price_last_updated_ts = clock.unix_timestamp;

    // Update last refresh time
    reserve.last_update_slot = clock.slot;
    reserve.last_update_ts = clock.unix_timestamp;

    let utilization_rate = reserve.current_utilization_rate()?;
    let borrow_rate = reserve.current_borrow_rate()?;
    let supply_rate = reserve.current_supply_rate()?;

    msg!("Reserve refreshed");
    msg!("Current utilization: {}%", utilization_rate as f64 / 100.0);
    msg!("Current borrow rate: {}%", borrow_rate as f64 / 100.0);
    msg!("Current supply rate: {}%", supply_rate as f64 / 100.0);

    emit!(crate::events::ReserveRefreshed {
        reserve: reserve.key(),
        slot: clock.slot,
        cumulative_borrow_rate: reserve.liquidity.cumulative_borrow_rate_bsf,
        market_price: reserve.liquidity.market_price_sf,
        available_amount: reserve.liquidity.available_amount,
        borrowed_amount: reserve.liquidity.borrowed_amount,
        utilization_rate,
        borrow_rate,
        supply_rate,
    });

    Ok(())
}
