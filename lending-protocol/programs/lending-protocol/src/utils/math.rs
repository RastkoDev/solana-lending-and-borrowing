use anchor_lang::prelude::*;
use crate::errors::LendingError;

/// Precision for scaled fixed-point numbers
pub const SCALE: u128 = 1_000_000_000_000_000_000; // 10^18

/// Basis points scale (100% = 10000)
pub const BPS_SCALE: u128 = 10_000;

/// Seconds per year for APR calculations
pub const SECONDS_PER_YEAR: i64 = 365 * 24 * 60 * 60;

/// Decimal math utilities
pub struct Decimal {
    pub value: u128,
}

impl Decimal {
    /// Create a new decimal from a scaled value
    pub fn from_scaled(value: u128) -> Self {
        Self { value }
    }

    /// Create a decimal from a native token amount with decimals
    pub fn from_amount(amount: u64, decimals: u8) -> Result<Self> {
        let scale_factor = 10u128
            .checked_pow(decimals as u32)
            .ok_or(error!(LendingError::MathOverflow))?;

        let value = (amount as u128)
            .checked_mul(SCALE)
            .ok_or(error!(LendingError::MathOverflow))?
            .checked_div(scale_factor)
            .ok_or(error!(LendingError::MathOverflow))?;

        Ok(Self { value })
    }

    /// Convert decimal back to native amount
    pub fn to_amount(&self, decimals: u8) -> Result<u64> {
        let scale_factor = 10u128
            .checked_pow(decimals as u32)
            .ok_or(error!(LendingError::MathOverflow))?;

        let amount = self.value
            .checked_mul(scale_factor)
            .ok_or(error!(LendingError::MathOverflow))?
            .checked_div(SCALE)
            .ok_or(error!(LendingError::MathOverflow))?;

        u64::try_from(amount).map_err(|_| error!(LendingError::MathOverflow))
    }

    /// Multiply two decimals
    pub fn mul(&self, other: &Decimal) -> Result<Self> {
        let value = self.value
            .checked_mul(other.value)
            .ok_or(error!(LendingError::MathOverflow))?
            .checked_div(SCALE)
            .ok_or(error!(LendingError::MathOverflow))?;

        Ok(Self { value })
    }

    /// Divide two decimals
    pub fn div(&self, other: &Decimal) -> Result<Self> {
        require!(other.value > 0, LendingError::MathOverflow);

        let value = self.value
            .checked_mul(SCALE)
            .ok_or(error!(LendingError::MathOverflow))?
            .checked_div(other.value)
            .ok_or(error!(LendingError::MathOverflow))?;

        Ok(Self { value })
    }

    /// Add two decimals
    pub fn add(&self, other: &Decimal) -> Result<Self> {
        let value = self.value
            .checked_add(other.value)
            .ok_or(error!(LendingError::MathOverflow))?;

        Ok(Self { value })
    }

    /// Subtract two decimals
    pub fn sub(&self, other: &Decimal) -> Result<Self> {
        let value = self.value
            .checked_sub(other.value)
            .ok_or(error!(LendingError::MathOverflow))?;

        Ok(Self { value })
    }

    /// Multiply by a basis point value (e.g., 7500 = 75%)
    pub fn mul_bps(&self, bps: u16) -> Result<Self> {
        let value = self.value
            .checked_mul(bps as u128)
            .ok_or(error!(LendingError::MathOverflow))?
            .checked_div(BPS_SCALE)
            .ok_or(error!(LendingError::MathOverflow))?;

        Ok(Self { value })
    }
}

/// Calculate compound interest
/// Formula: principal * (1 + rate)^time
/// We use a simplified version for small time periods:
/// new_amount = principal * (1 + (rate * time_elapsed / time_per_year))
pub fn compound_interest(
    principal: u64,
    annual_rate_bps: u16,
    time_elapsed_seconds: i64,
) -> Result<u64> {
    if time_elapsed_seconds == 0 || annual_rate_bps == 0 {
        return Ok(principal);
    }

    // Convert annual rate to per-second rate
    // rate_per_second = annual_rate / seconds_per_year
    let rate_scaled = (annual_rate_bps as u128)
        .checked_mul(SCALE)
        .ok_or(error!(LendingError::MathOverflow))?
        .checked_div(BPS_SCALE)
        .ok_or(error!(LendingError::MathOverflow))?
        .checked_mul(time_elapsed_seconds as u128)
        .ok_or(error!(LendingError::MathOverflow))?
        .checked_div(SECONDS_PER_YEAR as u128)
        .ok_or(error!(LendingError::MathOverflow))?;

    // new_principal = principal * (1 + rate_scaled)
    let interest_multiplier = SCALE
        .checked_add(rate_scaled)
        .ok_or(error!(LendingError::MathOverflow))?;

    let new_amount = (principal as u128)
        .checked_mul(interest_multiplier)
        .ok_or(error!(LendingError::MathOverflow))?
        .checked_div(SCALE)
        .ok_or(error!(LendingError::MathOverflow))?;

    u64::try_from(new_amount).map_err(|_| error!(LendingError::MathOverflow))
}

/// Calculate cumulative borrow rate multiplier
pub fn calculate_cumulative_rate(
    current_rate: u128,
    annual_borrow_rate_bps: u16,
    time_elapsed_seconds: i64,
) -> Result<u128> {
    if time_elapsed_seconds == 0 {
        return Ok(current_rate);
    }

    // Interest factor for the time period
    let interest_factor = compound_interest_factor(
        annual_borrow_rate_bps,
        time_elapsed_seconds,
    )?;

    let new_rate = current_rate
        .checked_mul(interest_factor)
        .ok_or(error!(LendingError::MathOverflow))?
        .checked_div(SCALE)
        .ok_or(error!(LendingError::MathOverflow))?;

    Ok(new_rate)
}

/// Calculate the interest factor (1 + rate * time)
fn compound_interest_factor(
    annual_rate_bps: u16,
    time_elapsed_seconds: i64,
) -> Result<u128> {
    let rate_scaled = (annual_rate_bps as u128)
        .checked_mul(SCALE)
        .ok_or(error!(LendingError::MathOverflow))?
        .checked_div(BPS_SCALE)
        .ok_or(error!(LendingError::MathOverflow))?
        .checked_mul(time_elapsed_seconds as u128)
        .ok_or(error!(LendingError::MathOverflow))?
        .checked_div(SECONDS_PER_YEAR as u128)
        .ok_or(error!(LendingError::MathOverflow))?;

    SCALE
        .checked_add(rate_scaled)
        .ok_or(error!(LendingError::MathOverflow))
}

/// Convert price with given decimals to scaled fixed-point
pub fn price_to_scaled(price: u64, decimals: u8) -> Result<u128> {
    Decimal::from_amount(price, decimals).map(|d| d.value)
}

/// Calculate value from amount and price
/// value = amount * price
pub fn calculate_value(amount: u64, price_sf: u128, decimals: u8) -> Result<u128> {
    let amount_decimal = Decimal::from_amount(amount, decimals)?;
    let price_decimal = Decimal::from_scaled(price_sf);

    amount_decimal.mul(&price_decimal).map(|d| d.value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decimal_from_amount() {
        // 1 SOL with 9 decimals
        let decimal = Decimal::from_amount(1_000_000_000, 9).unwrap();
        assert_eq!(decimal.value, SCALE);

        // 100 USDC with 6 decimals
        let decimal = Decimal::from_amount(100_000_000, 6).unwrap();
        assert_eq!(decimal.value, 100 * SCALE);
    }

    #[test]
    fn test_decimal_operations() {
        let a = Decimal::from_scaled(2 * SCALE); // 2.0
        let b = Decimal::from_scaled(SCALE / 2); // 0.5

        // Multiplication: 2.0 * 0.5 = 1.0
        let result = a.mul(&b).unwrap();
        assert_eq!(result.value, SCALE);

        // Division: 2.0 / 0.5 = 4.0
        let result = a.div(&b).unwrap();
        assert_eq!(result.value, 4 * SCALE);

        // Addition: 2.0 + 0.5 = 2.5
        let result = a.add(&b).unwrap();
        assert_eq!(result.value, (2 * SCALE) + (SCALE / 2));

        // Subtraction: 2.0 - 0.5 = 1.5
        let result = a.sub(&b).unwrap();
        assert_eq!(result.value, (2 * SCALE) - (SCALE / 2));
    }

    #[test]
    fn test_compound_interest() {
        // 1000 tokens at 10% APR for 1 year
        let principal = 1000;
        let rate_bps = 1000; // 10%
        let time = SECONDS_PER_YEAR;

        let result = compound_interest(principal, rate_bps, time).unwrap();
        assert_eq!(result, 1100); // 1000 * 1.10 = 1100
    }

    #[test]
    fn test_mul_bps() {
        let decimal = Decimal::from_scaled(1000 * SCALE); // 1000.0

        // 75% of 1000 = 750
        let result = decimal.mul_bps(7500).unwrap();
        assert_eq!(result.value, 750 * SCALE);

        // 100% of 1000 = 1000
        let result = decimal.mul_bps(10000).unwrap();
        assert_eq!(result.value, 1000 * SCALE);
    }
}
