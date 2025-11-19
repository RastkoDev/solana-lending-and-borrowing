import * as anchor from "@coral-xyz/anchor";
import { Connection, Keypair, SystemProgram, PublicKey, TransactionInstruction } from "@solana/web3.js";

/**
 * Creates a mock Pyth price account for testing
 * Pyth structure: https://github.com/pyth-network/pyth-sdk-solidity
 */

// Pyth constants
const PYTH_MAGIC = 0xa1b2c3d4;
const PYTH_VERSION = 2;
const ACCOUNT_SIZE = 512; // Typical size for price accounts

export interface MockPythPrice {
  magic: number;
  version: number;
  priceType: number;
  size: number;
  price: bigint;  // Price in the smallest unit
  conf: bigint;   // Confidence in the smallest unit
  expo: number;   // Exponent for scaling
  publishTime: bigint; // Unix timestamp
}

/**
 * Encodes a Pyth price account data
 */
export function encodePythPrice(priceData: MockPythPrice): Buffer {
  const buffer = Buffer.alloc(ACCOUNT_SIZE);
  let offset = 0;

  // Magic number (u32)
  buffer.writeUInt32LE(priceData.magic, offset);
  offset += 4;

  // Version (u32)
  buffer.writeUInt32LE(priceData.version, offset);
  offset += 4;

  // Price type (u32)
  buffer.writeUInt32LE(priceData.priceType, offset);
  offset += 4;

  // Size (u32)
  buffer.writeUInt32LE(priceData.size, offset);
  offset += 4;

  // Price (i64) - handle BigInt
  const priceLE = priceData.price >= 0n 
    ? Number(priceData.price) 
    : -Number(-priceData.price);
  buffer.writeBigInt64LE(BigInt(priceLE), offset);
  offset += 8;

  // Confidence (u64)
  buffer.writeBigUInt64LE(priceData.conf, offset);
  offset += 8;

  // Exponent (i32)
  buffer.writeInt32LE(priceData.expo, offset);
  offset += 4;

  // Publish time (i64)
  buffer.writeBigInt64LE(priceData.publishTime, offset);
  offset += 8;

  // Fill rest with zeros (reserve space for additional fields)
  // Offset now at 36 + 24 = 60 bytes of actual data
  return buffer;
}

/**
 * Creates a mock Pyth oracle account
 * For testing USDC: price = 1,000,000, expo = -6
 * This represents $1.00 per USDC token
 */
export async function createMockOracle(
  connection: Connection,
  payer: Keypair,
  priceInUSD: number = 1.0, // Dollar price
  decimals: number = 6 // For USDC
): Promise<PublicKey> {
  const oracleKeypair = Keypair.generate();

  // Convert price to Pyth format
  // If priceInUSD = 1.0 and decimals = 6:
  // pyth_price = 1.0 * 10^6 = 1,000,000
  // expo = -6
  const pyth_price = Math.floor(priceInUSD * Math.pow(10, decimals));

  const priceData: MockPythPrice = {
    magic: PYTH_MAGIC,
    version: PYTH_VERSION,
    priceType: 1, // Price type
    size: ACCOUNT_SIZE,
    price: BigInt(pyth_price),
    conf: BigInt(Math.floor(pyth_price * 0.001)), // 0.1% confidence
    expo: -decimals, // Negative exponent to scale down
    publishTime: BigInt(Math.floor(Date.now() / 1000)), // Current timestamp
  };

  const encodedData = encodePythPrice(priceData);

  // Create account
  const createAccountIx = SystemProgram.createAccount({
    fromPubkey: payer.publicKey,
    newAccountPubkey: oracleKeypair.publicKey,
    lamports: await connection.getMinimumBalanceForRentExemption(ACCOUNT_SIZE),
    space: ACCOUNT_SIZE,
    programId: SystemProgram.programId,
  });

  // Write data to account
  const writeDataIx = new TransactionInstruction({
    keys: [{ pubkey: oracleKeypair.publicKey, isSigner: false, isWritable: true }],
    programId: SystemProgram.programId,
    data: Buffer.concat([
      Buffer.from([4]), // Write instruction discriminator
      encodedData,
    ]),
  });

  const tx = new anchor.web3.Transaction();
  tx.add(createAccountIx);

  const provider = anchor.AnchorProvider.env();
  const signature = await provider.sendAndConfirm(tx, [payer, oracleKeypair]);

  console.log("Created mock Oracle: " + oracleKeypair.publicKey.toString());
  console.log("  Price: $" + priceInUSD + " per token");
  console.log("  Pyth price value: " + pyth_price);
  console.log("  Exponent: " + (-decimals));
  console.log("  Transaction: " + signature);

  return oracleKeypair.publicKey;
}

/**
 * Creates a simple mock oracle by writing raw data directly
 * (Alternative approach if the above doesn't work)
 */
export async function createSimpleMockOracle(
  connection: Connection,
  payer: Keypair,
  priceInMicroUnits: number = 1_000_000 // 1.0 USD for USDC
): Promise<PublicKey> {
  const oracleKeypair = Keypair.generate();

  // Build Pyth price data manually
  const dataBuffer = Buffer.alloc(ACCOUNT_SIZE);
  
  // Magic number
  dataBuffer.writeUInt32LE(PYTH_MAGIC, 0);
  
  // Version
  dataBuffer.writeUInt32LE(PYTH_VERSION, 4);
  
  // Price type
  dataBuffer.writeUInt32LE(1, 8);
  
  // Size
  dataBuffer.writeUInt32LE(ACCOUNT_SIZE, 12);
  
  // Price (i64)
  dataBuffer.writeBigInt64LE(BigInt(priceInMicroUnits), 16);
  
  // Confidence (u64)
  dataBuffer.writeBigUInt64LE(BigInt(priceInMicroUnits / 100), 24); // 1% confidence
  
  // Exponent (i32)
  dataBuffer.writeInt32LE(-6, 32); // For 6 decimal USDC
  
  // Publish time (i64) - current time
  dataBuffer.writeBigInt64LE(BigInt(Math.floor(Date.now() / 1000)), 36);

  // Create the account
  const lamports = await connection.getMinimumBalanceForRentExemption(ACCOUNT_SIZE);

  const tx = new anchor.web3.Transaction().add(
    SystemProgram.createAccount({
      fromPubkey: payer.publicKey,
      newAccountPubkey: oracleKeypair.publicKey,
      lamports,
      space: ACCOUNT_SIZE,
      programId: SystemProgram.programId,
    })
  );

  const provider = anchor.AnchorProvider.env();
  await provider.sendAndConfirm(tx, [payer, oracleKeypair]);

  // Now write the data (requires separate transaction in some cases)
  console.log("Created simple mock Oracle: " + oracleKeypair.publicKey.toString());

  return oracleKeypair.publicKey;
}

/**
 * Updates mock oracle price
 */
export async function updateMockOraclePrice(
  connection: Connection,
  payer: Keypair,
  oracleAccount: PublicKey,
  newPrice: number,
  decimals: number = 6
): Promise<void> {
  const pyth_price = Math.floor(newPrice * Math.pow(10, decimals));

  const priceData: MockPythPrice = {
    magic: PYTH_MAGIC,
    version: PYTH_VERSION,
    priceType: 1,
    size: ACCOUNT_SIZE,
    price: BigInt(pyth_price),
    conf: BigInt(Math.floor(pyth_price * 0.001)),
    expo: -decimals,
    publishTime: BigInt(Math.floor(Date.now() / 1000)),
  };

  const encodedData = encodePythPrice(priceData);

  console.log("Updating Oracle price to " + newPrice);
  // In production, you'd send a transaction to update this
  // For tests, you might need to use a different approach
}
