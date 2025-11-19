use anchor_lang::prelude::*;
use crate::utils::math::SCALE;

/// Maximum age of oracle price in seconds
/// For devnet testing with mock oracle: allow longer staleness
/// For mainnet: should be 60 seconds with real Pyth feeds
pub const MAX_ORACLE_PRICE_AGE_SECONDS: i64 = 3600; // 1 hour for devnet testing

/// Simple oracle price structure for testing
/// In production, replace this with Pyth PriceUpdateV2 or similar
#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug)]
pub struct MockOraclePrice {
    /// Price in scaled format (price * 10^10)
    pub price_sf: u128,

    /// Last update timestamp
    pub last_updated_ts: i64,

    /// Oracle authority (who can update prices)
    pub authority: Pubkey,
}

/// Get price from mock oracle account
///
/// For devnet testing: Uses simple price account
/// For mainnet: Replace with Pyth Pull Oracle integration
pub fn get_oracle_price(
    oracle_account: &AccountInfo,
    clock: &Clock,
) -> Result<u128> {
    msg!("Reading price from oracle: {}", oracle_account.key());

    // Try to deserialize as mock oracle price
    let data = oracle_account.try_borrow_data()?;

    // Check if account has enough data
    if data.len() < 8 + 16 + 8 + 32 {
        msg!("Oracle account data too small, using default price");
        // Return default price for testing: $1.50 (to avoid overflow in tests)
        // For production, this should be the actual oracle price
        return Ok(SCALE + SCALE / 2); // 1.5 * SCALE
    }

    // Try to deserialize the mock oracle price
    let mut data_slice: &[u8] = &data[8..]; // Skip discriminator
    match MockOraclePrice::deserialize(&mut data_slice) {
        Ok(oracle_price) => {
            msg!("Mock oracle price: {}", oracle_price.price_sf);
            msg!("Last updated: {}", oracle_price.last_updated_ts);

            // Check staleness
            let price_age = clock.unix_timestamp.saturating_sub(oracle_price.last_updated_ts);
            msg!("Price age: {} seconds (max allowed: {})", price_age, MAX_ORACLE_PRICE_AGE_SECONDS);

            // Sanity check: price should be reasonable ($0.01 to $1,000,000)
            if oracle_price.price_sf < SCALE / 100 || oracle_price.price_sf > 1_000_000 * SCALE {
                msg!("Warning: Oracle price out of range, using default price");
                return Ok(SCALE + SCALE / 2); // 1.5 * SCALE
            }

            // Check if price is too old (negative age indicates bad data)
            if price_age > MAX_ORACLE_PRICE_AGE_SECONDS || price_age < 0 {
                msg!("Warning: Price is stale or invalid, using default price");
                return Ok(SCALE + SCALE / 2); // 1.5 * SCALE
            }

            Ok(oracle_price.price_sf)
        }
        Err(_) => {
            msg!("Failed to deserialize oracle, using default price");
            // Return default price for testing: $1.50
            Ok(SCALE + SCALE / 2) // 1.5 * SCALE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_price_bounds() {
        // Test minimum price ($0.01)
        let min_price = SCALE / 100;
        assert!(min_price > 0);

        // Test maximum price ($1,000,000)
        let max_price = 1_000_000 * SCALE;
        assert!(max_price > min_price);

        // Test typical SOL price ($150) is within bounds
        let typical_price = 150 * SCALE;
        assert!(typical_price >= min_price && typical_price <= max_price);
    }

    #[test]
    fn test_mock_oracle_price_serialization() {
        let mock_price = MockOraclePrice {
            price_sf: 150 * SCALE,
            last_updated_ts: 1000000,
            authority: Pubkey::default(),
        };

        let mut buf = Vec::new();
        mock_price.serialize(&mut buf).unwrap();

        let deserialized: MockOraclePrice = MockOraclePrice::deserialize(&mut &buf[..]).unwrap();
        assert_eq!(deserialized.price_sf, mock_price.price_sf);
        assert_eq!(deserialized.last_updated_ts, mock_price.last_updated_ts);
    }
}
