use anchor_lang::prelude::*;

/// Maximum number of reserves a user can deposit into
pub const MAX_OBLIGATION_DEPOSITS: usize = 10;

/// Maximum number of reserves a user can borrow from
pub const MAX_OBLIGATION_BORROWS: usize = 5;

/// Obligation deposit (user's deposited collateral in a specific reserve)
#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug, Default, PartialEq)]
pub struct ObligationDeposit {
    /// Reserve this deposit is for
    pub reserve: Pubkey,

    /// Amount of collateral tokens deposited
    pub deposited_amount: u64,

    /// Market value in quote currency (cached for performance)
    pub market_value_sf: u128,
}

impl ObligationDeposit {
    pub fn is_empty(&self) -> bool {
        self.deposited_amount == 0
    }
}

/// Obligation borrow (user's borrowed amount from a specific reserve)
#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug, Default, PartialEq)]
pub struct ObligationBorrow {
    /// Reserve this borrow is from
    pub reserve: Pubkey,

    /// Borrowed amount in native token units
    pub borrowed_amount: u64,

    /// Cumulative borrow rate at the time of the borrow
    pub cumulative_borrow_rate_bsf: u128,

    /// Market value in quote currency (cached for performance)
    pub market_value_sf: u128,
}

impl ObligationBorrow {
    pub fn is_empty(&self) -> bool {
        self.borrowed_amount == 0
    }

    /// Calculate the total amount owed including accrued interest
    pub fn total_owed(&self, current_cumulative_rate: u128) -> Result<u64> {
        if self.cumulative_borrow_rate_bsf == 0 {
            return Ok(self.borrowed_amount);
        }

        let compounded = (self.borrowed_amount as u128)
            .checked_mul(current_cumulative_rate)
            .ok_or(error!(crate::errors::LendingError::MathOverflow))?
            .checked_div(self.cumulative_borrow_rate_bsf)
            .ok_or(error!(crate::errors::LendingError::MathOverflow))?;

        Ok(compounded as u64)
    }
}

/// User obligation account
/// Tracks all deposits and borrows for a single user across multiple reserves
#[account]
pub struct Obligation {
    /// Version of the obligation account
    pub version: u8,

    /// Last update slot
    pub last_update_slot: u64,

    /// Market this obligation belongs to
    pub market: Pubkey,

    /// Owner authority which can borrow/withdraw
    pub owner: Pubkey,

    /// Deposited collateral for each reserve
    pub deposits: Vec<ObligationDeposit>,

    /// Borrows from each reserve
    pub borrows: Vec<ObligationBorrow>,

    /// Cached total deposited value in quote currency
    pub deposited_value_sf: u128,

    /// Cached total borrowed value in quote currency
    pub borrowed_value_sf: u128,

    /// Reserved space for future upgrades
    pub _reserved: [u64; 32],
}

impl Obligation {
    pub const BASE_LEN: usize = 8 +    // discriminator
        1 +        // version
        8 +        // last_update_slot
        32 +       // market
        32 +       // owner
        4 +        // deposits vec length
        4 +        // borrows vec length
        16 +       // deposited_value_sf
        16 +       // borrowed_value_sf
        256;       // reserved (32 * 8)

    pub const DEPOSIT_LEN: usize = 32 + 8 + 16; // 56 bytes per deposit
    pub const BORROW_LEN: usize = 32 + 8 + 16 + 16; // 72 bytes per borrow

    pub const LEN: usize = Self::BASE_LEN +
        (Self::DEPOSIT_LEN * MAX_OBLIGATION_DEPOSITS) +
        (Self::BORROW_LEN * MAX_OBLIGATION_BORROWS);

    /// Initialize a new obligation
    pub fn init(&mut self, market: Pubkey, owner: Pubkey, slot: u64) {
        self.version = 1;
        self.last_update_slot = slot;
        self.market = market;
        self.owner = owner;
        self.deposits = Vec::with_capacity(MAX_OBLIGATION_DEPOSITS);
        self.borrows = Vec::with_capacity(MAX_OBLIGATION_BORROWS);
        self.deposited_value_sf = 0;
        self.borrowed_value_sf = 0;
    }

    /// Check if obligation is stale and needs refresh
    /// Allow a reasonable staleness window to prevent immediate failures
    pub fn is_stale(&self, slot: u64) -> bool {
        slot > self.last_update_slot + 10 // Allow 10 slots (~5 seconds) before considering stale
    }

    /// Find deposit for a specific reserve
    pub fn find_deposit(&self, reserve: &Pubkey) -> Option<usize> {
        self.deposits.iter().position(|d| &d.reserve == reserve)
    }

    /// Find borrow for a specific reserve
    pub fn find_borrow(&self, reserve: &Pubkey) -> Option<usize> {
        self.borrows.iter().position(|b| &b.reserve == reserve)
    }

    /// Add or update deposit
    pub fn add_or_update_deposit(
        &mut self,
        reserve: Pubkey,
        amount: u64,
        market_value: u128,
    ) -> Result<()> {
        if let Some(index) = self.find_deposit(&reserve) {
            // Update existing deposit
            self.deposits[index].deposited_amount = self.deposits[index]
                .deposited_amount
                .checked_add(amount)
                .ok_or(error!(crate::errors::LendingError::MathOverflow))?;
            self.deposits[index].market_value_sf = market_value;
        } else {
            // Add new deposit
            require!(
                self.deposits.len() < MAX_OBLIGATION_DEPOSITS,
                crate::errors::LendingError::ObligationDepositsFull
            );

            self.deposits.push(ObligationDeposit {
                reserve,
                deposited_amount: amount,
                market_value_sf: market_value,
            });
        }

        Ok(())
    }

    /// Add or update borrow
    pub fn add_or_update_borrow(
        &mut self,
        reserve: Pubkey,
        amount: u64,
        cumulative_rate: u128,
        market_value: u128,
    ) -> Result<()> {
        if let Some(index) = self.find_borrow(&reserve) {
            // Update existing borrow
            self.borrows[index].borrowed_amount = self.borrows[index]
                .borrowed_amount
                .checked_add(amount)
                .ok_or(error!(crate::errors::LendingError::MathOverflow))?;
            self.borrows[index].cumulative_borrow_rate_bsf = cumulative_rate;
            self.borrows[index].market_value_sf = market_value;
        } else {
            // Add new borrow
            require!(
                self.borrows.len() < MAX_OBLIGATION_BORROWS,
                crate::errors::LendingError::ObligationBorrowsFull
            );

            self.borrows.push(ObligationBorrow {
                reserve,
                borrowed_amount: amount,
                cumulative_borrow_rate_bsf: cumulative_rate,
                market_value_sf: market_value,
            });
        }

        Ok(())
    }

    /// Remove deposit if amount becomes zero
    pub fn remove_deposit_if_empty(&mut self, reserve: &Pubkey) {
        if let Some(index) = self.find_deposit(reserve) {
            if self.deposits[index].is_empty() {
                self.deposits.remove(index);
            }
        }
    }

    /// Remove borrow if amount becomes zero
    pub fn remove_borrow_if_empty(&mut self, reserve: &Pubkey) {
        if let Some(index) = self.find_borrow(reserve) {
            if self.borrows[index].is_empty() {
                self.borrows.remove(index);
            }
        }
    }

    /// Calculate health factor
    /// Health factor = (collateral_value * liquidation_threshold) / borrowed_value
    /// If < 1.0, the position can be liquidated
    /// Returns value in basis points (10000 = 1.0 = 100%)
    pub fn calculate_health_factor(
        &self,
        weighted_collateral_value: u128,
    ) -> Result<u128> {
        if self.borrowed_value_sf == 0 {
            // No borrows = maximum health
            return Ok(u128::MAX);
        }

        let health = weighted_collateral_value
            .checked_mul(10000)
            .ok_or(error!(crate::errors::LendingError::MathOverflow))?
            .checked_div(self.borrowed_value_sf)
            .ok_or(error!(crate::errors::LendingError::MathOverflow))?;

        Ok(health)
    }

    /// Check if obligation is healthy (can borrow more)
    pub fn is_healthy(&self, weighted_collateral_value: u128) -> Result<bool> {
        let health = self.calculate_health_factor(weighted_collateral_value)?;
        Ok(health >= 10000) // >= 100%
    }

    /// Check if obligation can be liquidated
    pub fn is_liquidatable(&self, weighted_collateral_value: u128) -> Result<bool> {
        if self.borrowed_value_sf == 0 {
            return Ok(false);
        }

        let health = self.calculate_health_factor(weighted_collateral_value)?;
        Ok(health < 10000) // < 100%
    }
}
