/**
 * The one transaction a staker's own wallet signs to stake, unstake, take coins back or claim new coins
 * from the OG SOL stake program. Pure: builds only, never reads, signs or sends. The server rebuilds it from
 * the same inputs to check that what the wallet signed is exactly what was rehearsed and shown.
 */
import { TOKEN_2022_PROGRAM_ID, createAssociatedTokenAccountIdempotentInstruction, getAssociatedTokenAddressSync } from "@solana/spl-token";
import { ComputeBudgetProgram, PublicKey, TransactionMessage, VersionedTransaction } from "@solana/web3.js";
import { OG_STAKE_MAX_SETTLES, type OgStakeAction } from "./og-stake";
import { ogStakeClaimIx, ogStakeSettleIx, ogStakeStakeIx, ogStakeUnstakeIx, ogStakeWithdrawIx } from "./og-stake-tx";

/** Coins launched here are Token-2022; the site only stakes those. */
export const OG_STAKE_TOKEN_PROGRAM = TOKEN_2022_PROGRAM_ID;

/** The staker's own coin account for a coin. */
export const ogStakeHolder = (mint: string, owner: string) => getAssociatedTokenAddressSync(new PublicKey(mint), new PublicKey(owner), false, OG_STAKE_TOKEN_PROGRAM);

export type OgStakeActionInput = { program: string; mint: string; owner: string; action: OgStakeAction; amount: bigint; settles: number; blockhash: string };

export function ogStakeActionTransaction(input: OgStakeActionInput): VersionedTransaction {
  if (!Number.isInteger(input.settles) || input.settles < 0 || input.settles > OG_STAKE_MAX_SETTLES) throw new Error("Too many settle steps");
  const owner = new PublicKey(input.owner), mint = new PublicKey(input.mint), holder = ogStakeHolder(input.mint, input.owner);
  const t = { program: new PublicKey(input.program), mint, tokenProgram: OG_STAKE_TOKEN_PROGRAM };
  // Coins come back to the staker's own coin account; it is created first if they closed it. Costs nothing when it exists.
  const receive = () => createAssociatedTokenAccountIdempotentInstruction(owner, holder, owner, mint, OG_STAKE_TOKEN_PROGRAM);
  const act = input.action === "stake" ? [ogStakeStakeIx(t, owner, holder, input.amount)]
    : input.action === "unstake" ? [ogStakeUnstakeIx(t, owner, input.amount)]
    : input.action === "withdraw" ? [receive(), ogStakeWithdrawIx(t, owner, holder)]
    : [receive(), ogStakeClaimIx(t, owner, holder)];
  const instructions = [ComputeBudgetProgram.setComputeUnitLimit({ units: 200_000 * (input.settles + 1) }), ...Array.from({ length: input.settles }, () => ogStakeSettleIx(t)), ...act];
  return new VersionedTransaction(new TransactionMessage({ payerKey: owner, recentBlockhash: input.blockhash, instructions }).compileToV0Message());
}
