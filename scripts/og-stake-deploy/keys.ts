/**
 * Derives the test-network deploy keys from the OG_STAKE_DEPLOY_SEED secret and writes them as key files for the
 * Solana tools. The same secret always gives the same two addresses, so nothing has to be kept on disk between runs.
 * Prints only the public addresses. Run: bun scripts/og-stake-deploy/keys.ts <output folder outside the project>
 * Pass "mainnet" as the second argument for the separate mainnet pair; without it the test-network pair is derived.
 */
import { chmodSync, mkdirSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { resolve } from "node:path";
import { Keypair } from "@solana/web3.js";

const seed = process.env["OG_STAKE_DEPLOY_SEED"]?.trim();
if (!seed || seed.length < 32) throw new Error("OG_STAKE_DEPLOY_SEED is not set.");
const out = resolve(process.argv[2] ?? "");
if (!process.argv[2] || out.startsWith(resolve(import.meta.dirname, "../.."))) throw new Error("Name a folder outside the project for the key files.");
mkdirSync(out, { recursive: true, mode: 0o700 });
const network = process.argv[3] === "mainnet" ? "mainnet" : "test-network";
for (const name of ["deployer", "program"] as const) {
  const key = Keypair.fromSeed(createHash("sha256").update(`og-sol-stake:${network}:${name}:${seed}`).digest());
  const path = `${out}/${name}.json`;
  writeFileSync(path, JSON.stringify(Array.from(key.secretKey)), { mode: 0o600 });
  chmodSync(path, 0o600);
  console.log(`${name} ${key.publicKey.toBase58()}`);
}
