import { Connection, PublicKey } from "@solana/web3.js";
import { OG_STAKE_MAINNET } from "../src/lib/og-stake";

export const PROGRAM = new PublicKey(OG_STAKE_MAINNET.programId);
export const connection = new Connection(process.env["RPC_URL"] ?? "https://api.mainnet-beta.solana.com", "confirmed");

export function address(text: string | undefined, what: string): PublicKey {
  try {
    return new PublicKey(text ?? "");
  } catch {
    console.error(`Give ${what} as a Solana address.`);
    process.exit(1);
  }
}

/** The network's clock, which is the clock the program uses. */
export async function chainTime(): Promise<bigint> {
  const time = await connection.getBlockTime(await connection.getSlot());
  return BigInt(time ?? Math.floor(Date.now() / 1000));
}
