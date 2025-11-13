use anchor_lang::prelude::*;

/// Reserve liquidity information
#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug, Default)]
pub struct ReserveLiquidity {
    /// SPL Token mint address for the reserve
    pub mint: Pubkey,

    /// SPL Token mint decimal places
    pub mint_decimals: u8,

    /// Reserve liquidity supply SPL Token account
    pub supply_vault: Pubkey,

    /// Total available liquidity (deposits - borrows)
    pub available_amount: u64,

    /// Total borrowed liquidity (in native token amount)
    pub borrowed_amount: u64,

    /// Cumulative borrow rate (used for interest calculations)
    pub cumulative_borrow_rate_bsf: u128, // BSF = Basis point scaled fixed point

    /// Market price in quote currency (with decimals)
    pub market_price_sf: u128, // SF = Scaled fixed point

    /// Last time the market price was updated
    pub market_price_last_updated_ts: i64,
}

/// Reserve collateral information
#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug, Default)]
pub struct ReserveCollateral {
    /// Reserve collateral SPL Token mint (LP tokens)
    pub mint: Pubkey,

    /// Reserve collateral SPL Token mint supply (total LP tokens minted)
    pub mint_total_supply: u64,

    /// Reserve collateral supply SPL Token account (holds LP tokens before redemption)
    pub supply_vault: Pubkey,
}

/// Reserve configuration parameters
#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug)]
pub struct ReserveConfig {
    /// Optimal utilization rate (in basis points, e.g., 8000 = 80%)
    pub optimal_utilization_rate: u16,

    /// Base interest rate at 0% utilization (basis points per year)
    pub min_borrow_rate: u16,

    /// Interest rate at optimal utilization (basis points per year)
    pub optimal_borrow_rate: u16,

    /// Max interest rate at 100% utilization (basis points per year)
    pub max_borrow_rate: u16,

    /// Loan to value ratio (max borrow value / collateral value, in basis points)
    /// Example: 7500 = 75% LTV
    pub loan_to_value_ratio: u16,

    /// Liquidation threshold (in basis points)
    /// Position can be liquidated when (borrowed value / collateral value) > this
    /// Example: 8500 = 85%
    pub liquidation_threshold: u16,

    /// Liquidation bonus (in basis points)
    /// Liquidator receives this bonus
    /// Example: 500 = 5% bonus
    pub liquidation_bonus: u16,

    /// Protocol fees (basis points of interest accrued)
    /// Example: 1000 = 10% of interest goes to protocol
    pub protocol_fee: u16,

    /// Maximum deposit limit for this reserve
    pub deposit_limit: u64,

    /// Maximum borrow limit for this reserve
    pub borrow_limit: u64,

    /// Fee account to send protocol fees to
    pub fee_receiver: Pubkey,

    /// Flag to enable/disable the reserve
    pub is_active: bool,
}

impl Default for ReserveConfig {
    fn default() -> Self {
        Self {
            optimal_utilization_rate: 8000, // 80%
            min_borrow_rate: 0,              // 0%
            optimal_borrow_rate: 1000,       // 10%
            max_borrow_rate: 15000,          // 150%
            loan_to_value_ratio: 7500,       // 75%
            liquidation_threshold: 8500,     // 85%
            liquidation_bonus: 500,          // 5%
            protocol_fee: 1000,              // 10%
            deposit_limit: u64::MAX,
            borrow_limit: u64::MAX,
            fee_receiver: Pubkey::default(),
            is_active: true,
        }
    }
}

/// Reserve state account
#[account]
pub struct Reserve {
    /// Version of the reserve account
    pub version: u8,

    /// Last update slot for this reserve
    pub last_update_slot: u64,

    /// Last update timestamp for this reserve
    pub last_update_ts: i64,

    /// Market this reserve belongs to
    pub market: Pubkey,

    /// Liquidity information
    pub liquidity: ReserveLiquidity,

    /// Collateral information
    pub collateral: ReserveCollateral,

    /// Configuration parameters
    pub config: ReserveConfig,

    /// Oracle price feed account (Pyth or Switchboard)
    pub oracle: Pubkey,
}

impl Reserve {
    pub const LEN: usize = 8 +     // discriminator
        1 +        // version
        8 +        // last_update_slot
        8 +        // last_update_ts
        32 +       // market
        (32 + 1 + 32 + 8 + 8 + 16 + 16 + 8) + // liquidity (137 bytes)
        (32 + 8 + 32) +                        // collateral (72 bytes)
        (2 + 2 + 2 + 2 + 2 + 2 + 2 + 2 + 8 + 8 + 32 + 1) + // config (65 bytes)
        32;        // oracle

    /// Check if the reserve needs to be refreshed
    /// Allow a reasonable staleness window to prevent immediate failures
    pub fn is_stale(&self, slot: u64) -> bool {
        slot > self.last_update_slot + 10 // Allow 10 slots (~5 seconds) before considering stale
    }

    /// Get current utilization rate (in basis points)
    /// Formula: borrowed / (available + borrowed)
    pub fn current_utilization_rate(&self) -> Result<u16> {
        let total = self.liquidity.available_amount
            .checked_add(self.liquidity.borrowed_amount)
            .ok_or(error!(crate::errors::LendingError::MathOverflow))?;

        if total == 0 {
            return Ok(0);
        }

        let utilization = (self.liquidity.borrowed_amount as u128)
            .checked_mul(10000)
            .ok_or(error!(crate::errors::LendingError::MathOverflow))?
            .checked_div(total as u128)
            .ok_or(error!(crate::errors::LendingError::MathOverflow))?;

        Ok(utilization as u16)
    }

    /// Calculate current borrow interest rate based on utilization
    /// Uses kinked rate model
    pub fn current_borrow_rate(&self) -> Result<u16> {
        let utilization = self.current_utilization_rate()?;
        let optimal_util = self.config.optimal_utilization_rate;

        if utilization <= optimal_util {
            // Before kink: linear interpolation from min to optimal rate
            let rate_range = self.config.optimal_borrow_rate
                .checked_sub(self.config.min_borrow_rate)
                .ok_or(error!(crate::errors::LendingError::InvalidReserveConfig))?;

            let rate = self.config.min_borrow_rate as u32 +
                ((rate_range as u32)
                    .checked_mul(utilization as u32)
                    .ok_or(error!(crate::errors::LendingError::MathOverflow))?
                    .checked_div(optimal_util as u32)
                    .ok_or(error!(crate::errors::LendingError::MathOverflow))?);

            Ok(rate as u16)
        } else {
            // After kink: steep increase from optimal to max rate
            let excess_util = utilization
                .checked_sub(optimal_util)
                .ok_or(error!(crate::errors::LendingError::MathOverflow))?;

            let rate_range = self.config.max_borrow_rate
                .checked_sub(self.config.optimal_borrow_rate)
                .ok_or(error!(crate::errors::LendingError::InvalidReserveConfig))?;

            let util_range = 10000u16
                .checked_sub(optimal_util)
                .ok_or(error!(crate::errors::LendingError::MathOverflow))?;

            let rate = self.config.optimal_borrow_rate as u32 +
                ((rate_range as u32)
                    .checked_mul(excess_util as u32)
                    .ok_or(error!(crate::errors::LendingError::MathOverflow))?
                    .checked_div(util_range as u32)
                    .ok_or(error!(crate::errors::LendingError::MathOverflow))?);

            Ok(rate as u16)
        }
    }

    /// Calculate current supply interest rate
    /// Formula: borrow_rate * utilization_rate * (1 - protocol_fee)
    pub fn current_supply_rate(&self) -> Result<u16> {
        let borrow_rate = self.current_borrow_rate()? as u32;
        let utilization = self.current_utilization_rate()? as u32;
        let protocol_fee = self.config.protocol_fee as u32;

        let rate = (borrow_rate
            .checked_mul(utilization)
            .ok_or(error!(crate::errors::LendingError::MathOverflow))?
            .checked_div(10000)
            .ok_or(error!(crate::errors::LendingError::MathOverflow))?)
            .checked_mul(10000u32.checked_sub(protocol_fee).unwrap())
            .ok_or(error!(crate::errors::LendingError::MathOverflow))?
            .checked_div(10000)
            .ok_or(error!(crate::errors::LendingError::MathOverflow))?;

        Ok(rate as u16)
    }
}
