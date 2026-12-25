/**
 * Addresses, instructions and account readers for the OG SOL stake program (`programs/og-sol-stake`).
 * Pure: builds and decodes, never signs or sends. Checked against the compiled program by
 * `scripts/og-stake-deploy/rehearse.ts` on a local validator.
 */
import { PublicKey, SystemProgram, TransactionInstruction } from "@solana/web3.js";

const text = (value: string) => new TextEncoder().encode(value);
const withAmount = (tag: number, amount: bigint) => {
  if (amount <= 0n || amount >= 1n << 64n) throw new Error("Amount out of range");
  const data = new Uint8Array(9);
  data[0] = tag;
  new DataView(data.buffer).setBigUint64(1, amount, true);
  return Buffer.from(data);
};
const meta = (pubkey: PublicKey, isWritable: boolean, isSigner = false) => ({ pubkey, isWritable, isSigner });

export const ogStakePool = (program: PublicKey, mint: PublicKey) => PublicKey.findProgramAddressSync([text("pool"), mint.toBytes()], program)[0];
export const ogStakeVault = (program: PublicKey, mint: PublicKey) => PublicKey.findProgramAddressSync([text("vault"), mint.toBytes()], program)[0];
export const ogStakeAccount = (program: PublicKey, mint: PublicKey, owner: PublicKey) =>
  PublicKey.findProgramAddressSync([text("stake"), ogStakePool(program, mint).toBytes(), owner.toBytes()], program)[0];

export type OgStakeTarget = { program: PublicKey; mint: PublicKey; tokenProgram: PublicKey };

/** Creates the coin's pool. Only succeeds once the pool address is already the coin's sole minter. */
export function ogStakeInitializeIx(t: OgStakeTarget, payer: PublicKey): TransactionInstruction {
  return new TransactionInstruction({
    programId: t.program,
    keys: [meta(payer, true, true), meta(t.mint, false), meta(ogStakePool(t.program, t.mint), true), meta(ogStakeVault(t.program, t.mint), true), meta(t.tokenProgram, false), meta(SystemProgram.programId, false)],
    data: Buffer.from([0]),
  });
}

export function ogStakeSettleIx(t: OgStakeTarget): TransactionInstruction {
  return new TransactionInstruction({ programId: t.program, keys: [meta(ogStakePool(t.program, t.mint), true)], data: Buffer.from([1]) });
}

export function ogStakeStakeIx(t: OgStakeTarget, owner: PublicKey, source: PublicKey, amount: bigint): TransactionInstruction {
  return new TransactionInstruction({
    programId: t.program,
    keys: [
      meta(owner, true, true), meta(ogStakePool(t.program, t.mint), true), meta(ogStakeAccount(t.program, t.mint, owner), true), meta(ogStakeVault(t.program, t.mint), true),
      meta(source, true), meta(t.mint, false), meta(t.tokenProgram, false), meta(SystemProgram.programId, false),
    ],
    data: withAmount(2, amount),
  });
}

export function ogStakeUnstakeIx(t: OgStakeTarget, owner: PublicKey, amount: bigint): TransactionInstruction {
  return new TransactionInstruction({
    programId: t.program,
    keys: [meta(owner, false, true), meta(ogStakePool(t.program, t.mint), true), meta(ogStakeAccount(t.program, t.mint, owner), true)],
    data: withAmount(3, amount),
  });
}

export function ogStakeWithdrawIx(t: OgStakeTarget, owner: PublicKey, destination: PublicKey): TransactionInstruction {
  return new TransactionInstruction({
    programId: t.program,
    keys: [
      meta(owner, false, true), meta(ogStakePool(t.program, t.mint), true), meta(ogStakeAccount(t.program, t.mint, owner), true), meta(ogStakeVault(t.program, t.mint), true),
      meta(destination, true), meta(t.mint, false), meta(t.tokenProgram, false),
    ],
    data: Buffer.from([4]),
  });
}

export function ogStakeClaimIx(t: OgStakeTarget, owner: PublicKey, destination: PublicKey): TransactionInstruction {
  return new TransactionInstruction({
    programId: t.program,
    keys: [meta(owner, false, true), meta(ogStakePool(t.program, t.mint), true), meta(ogStakeAccount(t.program, t.mint, owner), true), meta(t.mint, true), meta(destination, true), meta(t.tokenProgram, false)],
    data: Buffer.from([5]),
  });
}

export const OG_STAKE_POOL_BYTES = 155;
export const OG_STAKE_ACCOUNT_BYTES = 162;

export type OgStakePoolData = {
  mint: string; tokenProgram: string; startTs: bigint; epoch: bigint; supply: bigint; totalActive: bigint; activating: bigint; deactivating: bigint;
  acc: bigint; issued: bigint; minted: bigint; principal: bigint;
};

const u128 = (view: DataView, at: number) => view.getBigUint64(at, true) | (view.getBigUint64(at + 8, true) << 64n);

/** Reads a pool account. Null when the bytes are not a pool. */
export function ogStakeReadPool(bytes: Uint8Array): OgStakePoolData | null {
  if (bytes.length !== OG_STAKE_POOL_BYTES || bytes[0] !== 1) return null;
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  return {
    mint: new PublicKey(bytes.subarray(3, 35)).toBase58(), tokenProgram: new PublicKey(bytes.subarray(35, 67)).toBase58(),
    startTs: view.getBigInt64(67, true), epoch: view.getBigUint64(75, true), supply: view.getBigUint64(83, true), totalActive: view.getBigUint64(91, true),
    activating: view.getBigUint64(99, true), deactivating: view.getBigUint64(107, true), acc: u128(view, 115),
    issued: view.getBigUint64(131, true), minted: view.getBigUint64(139, true), principal: view.getBigUint64(147, true),
  };
}

export type OgStakeAccountData = {
  pool: string; owner: string; active: bigint; snap: bigint; pending: bigint; pendingEpoch: bigint; pendingAcc: bigint;
  cooling: bigint; coolingEpoch: bigint; coolingReward: bigint; withdrawable: bigint; owed: bigint;
};

/** Reads a stake account. Null when the bytes are not one. */
export function ogStakeReadAccount(bytes: Uint8Array): OgStakeAccountData | null {
  if (bytes.length !== OG_STAKE_ACCOUNT_BYTES || bytes[0] !== 2) return null;
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  return {
    pool: new PublicKey(bytes.subarray(2, 34)).toBase58(), owner: new PublicKey(bytes.subarray(34, 66)).toBase58(),
    active: view.getBigUint64(66, true), snap: u128(view, 74), pending: view.getBigUint64(90, true), pendingEpoch: view.getBigUint64(98, true), pendingAcc: u128(view, 106),
    cooling: view.getBigUint64(122, true), coolingEpoch: view.getBigUint64(130, true), coolingReward: view.getBigUint64(138, true),
    withdrawable: view.getBigUint64(146, true), owed: view.getBigUint64(154, true),
  };
}
