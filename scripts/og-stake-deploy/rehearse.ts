/**
 * Exercises a deployed OG SOL stake program on a validator you name: makes a throwaway 500M coin, hands its
 * minting right to the pool, creates the pool, stakes, and checks the refusals. Uses only test SOL.
 * Run: bun scripts/og-stake-deploy/rehearse.ts <rpc url> <program id> <payer keypair.json>
 * It refuses to run against mainnet.
 */
import { readFileSync } from "node:fs";
import { Connection, Keypair, PublicKey, SystemProgram, Transaction, sendAndConfirmTransaction } from "@solana/web3.js";
import {
  AuthorityType, TOKEN_2022_PROGRAM_ID, createAssociatedTokenAccountInstruction, createInitializeMint2Instruction, createMintToInstruction,
  createSetAuthorityInstruction, getAssociatedTokenAddressSync, getMintLen,
} from "@solana/spl-token";
import { OG_STAKE_GENESIS_UNITS } from "../../src/lib/og-stake";
import {
  ogStakeAccount, ogStakeClaimIx, ogStakeInitializeIx, ogStakePool, ogStakeReadAccount, ogStakeReadPool, ogStakeSettleIx, ogStakeStakeIx,
  ogStakeUnstakeIx, ogStakeVault, ogStakeWithdrawIx,
} from "../../src/lib/og-stake-tx";

const [url, programText, payerPath] = process.argv.slice(2);
if (!url || !programText || !payerPath) throw new Error("usage: rehearse.ts <rpc url> <program id> <payer keypair.json>");
const connection = new Connection(url, "confirmed");
const MAINNET = "5eykt4UsFv8P8NJdTREpY1vzqKqZKvdpKuc147dw2N9d";
if ((await connection.getGenesisHash()) === MAINNET) throw new Error("This rehearsal never runs on mainnet.");
const program = new PublicKey(programText);
const payer = Keypair.fromSecretKey(Uint8Array.from(JSON.parse(readFileSync(payerPath, "utf8")) as number[]));
const send = (tx: Transaction, extra: Keypair[] = []) => sendAndConfirmTransaction(connection, tx, [payer, ...extra], { commitment: "confirmed" });
const refused = async (label: string, tx: Transaction, code: number) => {
  try { await send(tx); } catch (error) {
    const logs = String((error as { logs?: string[] }).logs?.join("\n") ?? error);
    if (!logs.includes(`custom program error: 0x${code.toString(16)}`)) throw new Error(`${label}: refused, but not with error ${code}\n${logs}`);
    console.log(`ok  refused: ${label}`);
    return;
  }
  throw new Error(`${label}: was accepted`);
};

const info = await connection.getAccountInfo(program);
if (!info?.executable) throw new Error("No program at that address.");
console.log(`program ${program.toBase58()} on ${url}`);

const mint = Keypair.generate(), token = TOKEN_2022_PROGRAM_ID;
const t = { program, mint: mint.publicKey, tokenProgram: token };
const pool = ogStakePool(program, mint.publicKey), vault = ogStakeVault(program, mint.publicKey);
const wallet = getAssociatedTokenAddressSync(mint.publicKey, payer.publicKey, false, token);
const space = getMintLen([]);
await send(new Transaction().add(
  SystemProgram.createAccount({ fromPubkey: payer.publicKey, newAccountPubkey: mint.publicKey, lamports: await connection.getMinimumBalanceForRentExemption(space), space, programId: token }),
  createInitializeMint2Instruction(mint.publicKey, 9, payer.publicKey, null, token),
  createAssociatedTokenAccountInstruction(payer.publicKey, wallet, payer.publicKey, mint.publicKey, token),
  createMintToInstruction(mint.publicKey, wallet, payer.publicKey, OG_STAKE_GENESIS_UNITS, [], token),
), [mint]);
console.log(`ok  test coin ${mint.publicKey.toBase58()} with 500M`);

await refused("pool before the coin hands over minting", new Transaction().add(ogStakeInitializeIx(t, payer.publicKey)), 9);
await send(new Transaction().add(createSetAuthorityInstruction(mint.publicKey, payer.publicKey, AuthorityType.MintTokens, pool, [], token), ogStakeInitializeIx(t, payer.publicKey)));
const made = ogStakeReadPool((await connection.getAccountInfo(pool))!.data);
if (!made || made.mint !== mint.publicKey.toBase58() || made.supply !== OG_STAKE_GENESIS_UNITS || made.epoch !== 0n) throw new Error("The pool account is not what was expected.");
console.log(`ok  pool ${pool.toBase58()} created; it is the coin's only minter`);
await refused("creating the pool twice", new Transaction().add(ogStakeInitializeIx(t, payer.publicKey)), 15);
try { await send(new Transaction().add(createMintToInstruction(mint.publicKey, wallet, payer.publicKey, 1n, [], token))); throw new Error("minted"); }
catch (error) { if ((error as Error).message === "minted") throw new Error("The creator could still mint."); console.log("ok  refused: the creator minting on their own"); }

const amount = 1_000n * 1_000_000_000n;
await send(new Transaction().add(ogStakeStakeIx(t, payer.publicKey, wallet, amount)));
const stake = ogStakeReadAccount((await connection.getAccountInfo(ogStakeAccount(program, mint.publicKey, payer.publicKey)))!.data);
const held = BigInt((await connection.getTokenAccountBalance(vault)).value.amount);
const after = ogStakeReadPool((await connection.getAccountInfo(pool))!.data)!;
if (!stake || stake.pending !== amount || stake.owner !== payer.publicKey.toBase58() || held !== amount || after.principal !== amount || after.activating !== amount) throw new Error("The stake was not recorded as expected.");
console.log("ok  staked 1,000 coins: vault holds them, earning starts next epoch");
await send(new Transaction().add(ogStakeSettleIx(t)));
console.log("ok  settle (nothing to settle inside the first epoch)");
await refused("claiming before anything is earned", new Transaction().add(ogStakeClaimIx(t, payer.publicKey, wallet)), 4);
await refused("unstaking coins that are not earning yet", new Transaction().add(ogStakeUnstakeIx(t, payer.publicKey, 1n)), 2);
await refused("withdrawing with nothing unstaked", new Transaction().add(ogStakeWithdrawIx(t, payer.publicKey, wallet)), 3);
console.log("\nRehearsal passed. Rewards and withdrawals need two-day epochs to pass, so they are covered by the program's own tests, not here.");
