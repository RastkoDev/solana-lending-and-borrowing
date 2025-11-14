use anchor_lang::prelude::*;
use anchor_lang::solana_program::clock::Clock;
use pyth_sdk_solana::load_price_feed_from_account_info;
use crate::errors::LendingError;
use crate::utils::math::SCALE;

/// Maximum age of oracle price in seconds
/// Production setting: 60 seconds for secure operation with fresh mainnet Pyth feeds
pub const MAX_ORACLE_PRICE_AGE_SECONDS: i64 = 60;

/// Get price from Pyth oracle account
pub fn get_oracle_price(
    oracle_account: &AccountInfo,
    clock: &Clock,
) -> Result<u128> {
    msg!("Loading Pyth price feed from account: {}", oracle_account.key());
    msg!("Account owner: {}", oracle_account.owner);
    msg!("Account data length: {}", oracle_account.data_len());

    // Load the Pyth price feed using official SDK
    let price_feed = load_price_feed_from_account_info(oracle_account)
        .map_err(|e| {
            msg!("Failed to load price feed: {:?}", e);
            LendingError::InvalidOraclePrice
        })?;

    msg!("Price feed loaded successfully");

    // Get the current price (use unchecked first to see what we get)
    let price_data = price_feed.get_price_unchecked();

    msg!("Raw price data - price: {}, expo: {}, conf: {}, publish_time: {}",
         price_data.price,
         price_data.expo,
         price_data.conf,
         price_data.publish_time);

    // Check staleness
    let price_age = clock.unix_timestamp.saturating_sub(price_data.publish_time);
    msg!("Price age: {} seconds (max allowed: {})", price_age, MAX_ORACLE_PRICE_AGE_SECONDS);

    require!(
        price_age <= MAX_ORACLE_PRICE_AGE_SECONDS,
        LendingError::StaleOraclePrice
    );

    // Ensure price is positive
    require!(
        price_data.price > 0,
        LendingError::InvalidOraclePrice
    );

    // Convert Pyth price to our internal scaled format
    // Pyth price has format: price * 10^expo
    // We want: price scaled to SCALE (10^10)
    let price_value = price_data.price as u128;
    let scaled_price = if price_data.expo < 0 {
        // Most common case: negative exponent
        // e.g., price = 150500000, expo = -6 means $150.50
        let expo_abs = (-price_data.expo) as u32;
        price_value
            .checked_mul(SCALE)
            .and_then(|p| p.checked_div(10u128.pow(expo_abs)))
            .ok_or(LendingError::MathOverflow)?
    } else {
        // Positive exponent (rare)
        let expo_abs = price_data.expo as u32;
        price_value
            .checked_mul(10u128.pow(expo_abs))
            .and_then(|p| p.checked_mul(SCALE))
            .ok_or(LendingError::MathOverflow)?
    };

    msg!("Scaled price: {}", scaled_price);

    // Sanity check: price should be reasonable ($1 to $1,000,000)
    require!(
        scaled_price >= 1 * SCALE && scaled_price <= 1_000_000 * SCALE,
        LendingError::InvalidOraclePrice
    );

    Ok(scaled_price)
}

/// Helper function to get price without clock (for non-critical paths)
pub fn get_oracle_price_unchecked(oracle_account: &AccountInfo) -> Result<u128> {
    let price_feed = load_price_feed_from_account_info(oracle_account)
        .map_err(|_| LendingError::InvalidOraclePrice)?;

    let price_data = price_feed.get_price_unchecked();

    require!(
        price_data.price > 0,
        LendingError::InvalidOraclePrice
    );

    let price_value = price_data.price as u128;
    let scaled_price = if price_data.expo < 0 {
        let expo_abs = (-price_data.expo) as u32;
        price_value
            .checked_mul(SCALE)
            .and_then(|p| p.checked_div(10u128.pow(expo_abs)))
            .ok_or(LendingError::MathOverflow)?
    } else {
        let expo_abs = price_data.expo as u32;
        price_value
            .checked_mul(10u128.pow(expo_abs))
            .and_then(|p| p.checked_mul(SCALE))
            .ok_or(LendingError::MathOverflow)?
    };

    require!(
        scaled_price >= 1 * SCALE && scaled_price <= 1_000_000 * SCALE,
        LendingError::InvalidOraclePrice
    );

    Ok(scaled_price)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_price_scaling() {
        // Test scaling logic
        // Example: SOL price = $150.50
        // Pyth: price = 150500000, expo = -6

        let price: i64 = 150_500_000;
        let expo: i32 = -6;
        let price_u128 = price as u128;

        let expo_abs = (-expo) as u32;
        let scaled = price_u128
            .checked_mul(SCALE)
            .and_then(|p| p.checked_div(10u128.pow(expo_abs)))
            .unwrap();

        // Expected: 150.50 * SCALE
        let expected = (150_500_000u128 * SCALE) / 1_000_000;
        assert_eq!(scaled, expected);
    }
}
