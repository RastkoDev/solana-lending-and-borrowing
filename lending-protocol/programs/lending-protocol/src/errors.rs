use anchor_lang::prelude::*;

#[error_code]
pub enum LendingError {
    #[msg("Invalid market authority")]
    InvalidMarketAuthority,

    #[msg("Invalid reserve owner")]
    InvalidReserveOwner,

    #[msg("Invalid obligation owner")]
    InvalidObligationOwner,

    #[msg("Insufficient collateral")]
    InsufficientCollateral,

    #[msg("Insufficient liquidity")]
    InsufficientLiquidity,

    #[msg("Borrow amount too small")]
    BorrowTooSmall,

    #[msg("Borrow amount too large")]
    BorrowTooLarge,

    #[msg("Invalid oracle price")]
    InvalidOraclePrice,

    #[msg("Oracle price stale")]
    OraclePriceStale,

    #[msg("Reserve is stale and must be refreshed")]
    ReserveStale,

    #[msg("Withdraw amount too large")]
    WithdrawTooLarge,

    #[msg("Obligation is not healthy")]
    ObligationUnhealthy,

    #[msg("Obligation is healthy and cannot be liquidated")]
    ObligationHealthy,

    #[msg("Invalid amount")]
    InvalidAmount,

    #[msg("Math overflow")]
    MathOverflow,

    #[msg("Invalid reserve configuration")]
    InvalidReserveConfig,

    #[msg("Reserve is disabled")]
    ReserveDisabled,

    #[msg("Invalid market owner")]
    InvalidMarketOwner,

    #[msg("Deposit exceeds reserve limit")]
    DepositLimitExceeded,

    #[msg("Borrow exceeds reserve limit")]
    BorrowLimitExceeded,

    #[msg("Invalid liquidation amount")]
    InvalidLiquidationAmount,

    #[msg("Liquidation amount too small")]
    LiquidationTooSmall,

    #[msg("Liquidation amount too large")]
    LiquidationTooLarge,

    #[msg("Obligation deposit not found")]
    ObligationDepositNotFound,

    #[msg("Obligation borrow not found")]
    ObligationBorrowNotFound,

    #[msg("Obligation deposits are full")]
    ObligationDepositsFull,

    #[msg("Obligation borrows are full")]
    ObligationBorrowsFull,

    #[msg("Invalid obligation")]
    InvalidObligation,

    #[msg("Obligation reserve limit exceeded")]
    ObligationReserveLimitExceeded,

    #[msg("Invalid token account")]
    InvalidTokenAccount,

    #[msg("Invalid signer")]
    InvalidSigner,

    #[msg("Oracle price is stale")]
    StaleOraclePrice,

    #[msg("Flash loans are not allowed - cannot borrow and repay in same slot")]
    FlashLoanNotAllowed,

    #[msg("Market is paused - operations are temporarily disabled")]
    MarketPaused,
}
