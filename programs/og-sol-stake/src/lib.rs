//! OG SOL stake: staking and scheduled minting for coins launched in the OG SOL style.
//!
//! One pool per coin, at an address derived from the coin. The pool is the coin's only minter and has no
//! owner, no settings and no instruction that changes the rules, hands the minting right on, or moves staked
//! coins anywhere but back to the staker who put them in. The rules live in `state.rs` and `math.rs`.
//!
//! NOT DEPLOYED AND NOT INDEPENDENTLY REVIEWED. It must not hold real money as it is.

pub mod math;
pub mod state;

use solana_program::{
    account_info::{next_account_info, AccountInfo},
    entrypoint::ProgramResult,
    instruction::{AccountMeta, Instruction},
    program::{invoke, invoke_signed},
    program_error::ProgramError,
    pubkey::Pubkey,
    rent::Rent,
    system_instruction, system_program,
    sysvar::{clock::Clock, Sysvar},
};
use state::{Pool, RuleError, Stake};

pub const TOKEN_PROGRAM: Pubkey = solana_program::pubkey!("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA");
pub const TOKEN_2022_PROGRAM: Pubkey = solana_program::pubkey!("TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb");

pub const POOL_SEED: &[u8] = b"pool";
pub const VAULT_SEED: &[u8] = b"vault";
pub const STAKE_SEED: &[u8] = b"stake";

pub const POOL_TAG: u8 = 1;
pub const STAKE_TAG: u8 = 2;
pub const POOL_LEN: usize = 155;
pub const STAKE_LEN: usize = 162;
/// A token account with no extensions, in both token programs.
pub const TOKEN_ACCOUNT_LEN: usize = 165;
/// A mint with no extensions.
pub const MINT_LEN: usize = 82;
/// Finished epochs one instruction settles at most.
pub const MAX_SETTLE_STEPS: u64 = 64;
/// Token-2022 mint extensions a coin may carry: the pointer to its name and picture, and that metadata itself.
/// Anything else (transfer fees, hooks, a permanent delegate, frozen-by-default accounts...) is refused,
/// because it could take or trap staked coins.
pub const ALLOWED_MINT_EXTENSIONS: [u16; 2] = [18, 19];

/// Custom error codes, in the order clients see them.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StakeError {
    SettleFirst = 0,
    ZeroAmount = 1,
    NotEnoughActive = 2,
    NothingToWithdraw = 3,
    NothingToClaim = 4,
    Overflow = 5,
    Invariant = 6,
    WrongTokenProgram = 7,
    MintNotGenesis = 8,
    MintAuthorityNotPool = 9,
    MintCanBeFrozen = 10,
    MintExtensionRefused = 11,
    WrongAddress = 12,
    WrongOwner = 13,
    TransferMismatch = 14,
    AlreadyInitialized = 15,
}

impl From<StakeError> for ProgramError {
    fn from(e: StakeError) -> Self {
        ProgramError::Custom(e as u32)
    }
}

fn rule(e: RuleError) -> ProgramError {
    match e {
        RuleError::SettleFirst => StakeError::SettleFirst,
        RuleError::ZeroAmount => StakeError::ZeroAmount,
        RuleError::NotEnoughActive => StakeError::NotEnoughActive,
        RuleError::NothingToWithdraw => StakeError::NothingToWithdraw,
        RuleError::NothingToClaim => StakeError::NothingToClaim,
        RuleError::Overflow => StakeError::Overflow,
        RuleError::Invariant => StakeError::Invariant,
    }
    .into()
}

// ---------- account data ----------

struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> [u8; N] {
        let (head, rest) = self.0.split_at(N);
        self.0 = rest;
        head.try_into().unwrap()
    }
    fn u8(&mut self) -> u8 { self.take::<1>()[0] }
    fn u64(&mut self) -> u64 { u64::from_le_bytes(self.take()) }
    fn i64(&mut self) -> i64 { i64::from_le_bytes(self.take()) }
    fn u128(&mut self) -> u128 { u128::from_le_bytes(self.take()) }
    fn key(&mut self) -> Pubkey { Pubkey::new_from_array(self.take()) }
}

pub struct PoolAccount {
    pub bump: u8,
    pub vault_bump: u8,
    pub mint: Pubkey,
    pub token_program: Pubkey,
    pub pool: Pool,
}

impl PoolAccount {
    pub fn unpack(data: &[u8]) -> Result<Self, ProgramError> {
        if data.len() != POOL_LEN || data[0] != POOL_TAG {
            return Err(ProgramError::InvalidAccountData);
        }
        let mut r = Reader(&data[1..]);
        Ok(PoolAccount {
            bump: r.u8(),
            vault_bump: r.u8(),
            mint: r.key(),
            token_program: r.key(),
            pool: Pool {
                start_ts: r.i64(),
                epoch: r.u64(),
                supply: r.u64(),
                total_active: r.u64(),
                activating: r.u64(),
                deactivating: r.u64(),
                acc: r.u128(),
                issued: r.u64(),
                minted: r.u64(),
                principal: r.u64(),
            },
        })
    }

    pub fn pack(&self, data: &mut [u8]) {
        let p = &self.pool;
        let mut out = Vec::with_capacity(POOL_LEN);
        out.extend_from_slice(&[POOL_TAG, self.bump, self.vault_bump]);
        out.extend_from_slice(self.mint.as_ref());
        out.extend_from_slice(self.token_program.as_ref());
        out.extend_from_slice(&p.start_ts.to_le_bytes());
        for v in [p.epoch, p.supply, p.total_active, p.activating, p.deactivating] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&p.acc.to_le_bytes());
        for v in [p.issued, p.minted, p.principal] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        data.copy_from_slice(&out);
    }
}

pub struct StakeAccount {
    pub bump: u8,
    pub pool: Pubkey,
    pub owner: Pubkey,
    pub stake: Stake,
}

impl StakeAccount {
    pub fn unpack(data: &[u8]) -> Result<Self, ProgramError> {
        if data.len() != STAKE_LEN || data[0] != STAKE_TAG {
            return Err(ProgramError::InvalidAccountData);
        }
        let mut r = Reader(&data[1..]);
        Ok(StakeAccount {
            bump: r.u8(),
            pool: r.key(),
            owner: r.key(),
            stake: Stake {
                active: r.u64(),
                snap: r.u128(),
                pending: r.u64(),
                pending_epoch: r.u64(),
                pending_acc: r.u128(),
                cooling: r.u64(),
                cooling_epoch: r.u64(),
                cooling_reward: r.u64(),
                withdrawable: r.u64(),
                owed: r.u64(),
            },
        })
    }

    pub fn pack(&self, data: &mut [u8]) {
        let s = &self.stake;
        let mut out = Vec::with_capacity(STAKE_LEN);
        out.extend_from_slice(&[STAKE_TAG, self.bump]);
        out.extend_from_slice(self.pool.as_ref());
        out.extend_from_slice(self.owner.as_ref());
        out.extend_from_slice(&s.active.to_le_bytes());
        out.extend_from_slice(&s.snap.to_le_bytes());
        out.extend_from_slice(&s.pending.to_le_bytes());
        out.extend_from_slice(&s.pending_epoch.to_le_bytes());
        out.extend_from_slice(&s.pending_acc.to_le_bytes());
        for v in [s.cooling, s.cooling_epoch, s.cooling_reward, s.withdrawable, s.owed] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        data.copy_from_slice(&out);
    }
}

// ---------- the coin ----------

/// Checks that a coin is exactly a fresh OG SOL coin whose only minter is `pool`.
pub fn check_mint(data: &[u8], token_program: &Pubkey, pool: &Pubkey) -> Result<(), StakeError> {
    if data.len() < MINT_LEN {
        return Err(StakeError::MintNotGenesis);
    }
    let authority_set = u32::from_le_bytes(data[0..4].try_into().unwrap());
    let supply = u64::from_le_bytes(data[36..44].try_into().unwrap());
    let freeze_set = u32::from_le_bytes(data[46..50].try_into().unwrap());
    if data[45] != 1 || data[44] != math::DECIMALS || supply != math::GENESIS_UNITS {
        return Err(StakeError::MintNotGenesis);
    }
    if authority_set != 1 || &data[4..36] != pool.as_ref() {
        return Err(StakeError::MintAuthorityNotPool);
    }
    if freeze_set != 0 {
        return Err(StakeError::MintCanBeFrozen);
    }
    if data.len() == MINT_LEN {
        return Ok(());
    }
    // Anything longer is a Token-2022 mint with extensions: byte 165 says "mint", then type/length/value records.
    if *token_program != TOKEN_2022_PROGRAM || data.len() <= TOKEN_ACCOUNT_LEN || data[TOKEN_ACCOUNT_LEN] != 1 {
        return Err(StakeError::MintExtensionRefused);
    }
    let mut at = TOKEN_ACCOUNT_LEN + 1;
    while at + 4 <= data.len() {
        let kind = u16::from_le_bytes([data[at], data[at + 1]]);
        let len = u16::from_le_bytes([data[at + 2], data[at + 3]]) as usize;
        if kind == 0 {
            // unused space: it must really be unused
            if data[at..].iter().any(|b| *b != 0) {
                return Err(StakeError::MintExtensionRefused);
            }
            return Ok(());
        }
        if !ALLOWED_MINT_EXTENSIONS.contains(&kind) || at + 4 + len > data.len() {
            return Err(StakeError::MintExtensionRefused);
        }
        at += 4 + len;
    }
    if data[at..].iter().any(|b| *b != 0) {
        return Err(StakeError::MintExtensionRefused);
    }
    Ok(())
}

fn token_amount(account: &AccountInfo) -> Result<u64, ProgramError> {
    let data = account.try_borrow_data()?;
    if data.len() < TOKEN_ACCOUNT_LEN {
        return Err(ProgramError::InvalidAccountData);
    }
    Ok(u64::from_le_bytes(data[64..72].try_into().unwrap()))
}

fn token_ix(program: &Pubkey, tag: u8, amount: u64, accounts: Vec<AccountMeta>) -> Instruction {
    let mut data = Vec::with_capacity(10);
    data.push(tag);
    data.extend_from_slice(&amount.to_le_bytes());
    data.push(math::DECIMALS);
    Instruction { program_id: *program, accounts, data }
}

/// TransferChecked
fn transfer_ix(program: &Pubkey, from: &Pubkey, mint: &Pubkey, to: &Pubkey, authority: &Pubkey, amount: u64) -> Instruction {
    token_ix(program, 12, amount, vec![AccountMeta::new(*from, false), AccountMeta::new_readonly(*mint, false), AccountMeta::new(*to, false), AccountMeta::new_readonly(*authority, true)])
}

/// MintToChecked
fn mint_ix(program: &Pubkey, mint: &Pubkey, to: &Pubkey, authority: &Pubkey, amount: u64) -> Instruction {
    token_ix(program, 14, amount, vec![AccountMeta::new(*mint, false), AccountMeta::new(*to, false), AccountMeta::new_readonly(*authority, true)])
}

/// Creates a program-owned account at a derived address, also when someone sent lamports there first.
fn create_at<'a>(payer: &AccountInfo<'a>, target: &AccountInfo<'a>, system: &AccountInfo<'a>, space: usize, owner: &Pubkey, seeds: &[&[u8]]) -> ProgramResult {
    if *target.owner != system_program::ID || !target.data_is_empty() {
        return Err(StakeError::AlreadyInitialized.into());
    }
    let need = Rent::get()?.minimum_balance(space);
    let have = target.lamports();
    if have < need {
        invoke(&system_instruction::transfer(payer.key, target.key, need - have), &[payer.clone(), target.clone(), system.clone()])?;
    }
    invoke_signed(&system_instruction::allocate(target.key, space as u64), &[target.clone(), system.clone()], &[seeds])?;
    invoke_signed(&system_instruction::assign(target.key, owner), &[target.clone(), system.clone()], &[seeds])
}

// ---------- shared checks ----------

fn load_pool(program_id: &Pubkey, account: &AccountInfo) -> Result<PoolAccount, ProgramError> {
    if account.owner != program_id {
        return Err(StakeError::WrongOwner.into());
    }
    let pool = PoolAccount::unpack(&account.try_borrow_data()?)?;
    let expected = Pubkey::create_program_address(&[POOL_SEED, pool.mint.as_ref(), &[pool.bump]], program_id).map_err(|_| StakeError::WrongAddress)?;
    if expected != *account.key {
        return Err(StakeError::WrongAddress.into());
    }
    Ok(pool)
}

fn load_stake(program_id: &Pubkey, account: &AccountInfo, pool: &Pubkey, owner: &Pubkey) -> Result<StakeAccount, ProgramError> {
    if account.owner != program_id {
        return Err(StakeError::WrongOwner.into());
    }
    let stake = StakeAccount::unpack(&account.try_borrow_data()?)?;
    let expected = Pubkey::create_program_address(&[STAKE_SEED, pool.as_ref(), owner.as_ref(), &[stake.bump]], program_id).map_err(|_| StakeError::WrongAddress)?;
    if expected != *account.key || stake.pool != *pool || stake.owner != *owner {
        return Err(StakeError::WrongAddress.into());
    }
    Ok(stake)
}

fn vault_of(program_id: &Pubkey, pool: &PoolAccount) -> Result<Pubkey, ProgramError> {
    Pubkey::create_program_address(&[VAULT_SEED, pool.mint.as_ref(), &[pool.vault_bump]], program_id).map_err(|_| StakeError::WrongAddress.into())
}

fn signer(account: &AccountInfo) -> ProgramResult {
    if account.is_signer { Ok(()) } else { Err(ProgramError::MissingRequiredSignature) }
}

/// The clock, and the pool caught up with it (or SettleFirst when it is more than MAX_SETTLE_STEPS behind).
fn caught_up(pool: &mut Pool) -> Result<i64, ProgramError> {
    let now = Clock::get()?.unix_timestamp;
    if pool.settle(now, MAX_SETTLE_STEPS).map_err(rule)? { Ok(now) } else { Err(StakeError::SettleFirst.into()) }
}

// ---------- instructions ----------

/// 0 · Initialize: [payer (signer, writable), mint, pool (writable), vault (writable), token program, system program]
/// Anyone may call it; it only succeeds for a coin that already made this pool its sole minter.
fn initialize(program_id: &Pubkey, accounts: &[AccountInfo]) -> ProgramResult {
    let it = &mut accounts.iter();
    let payer = next_account_info(it)?;
    let mint = next_account_info(it)?;
    let pool_info = next_account_info(it)?;
    let vault = next_account_info(it)?;
    let token = next_account_info(it)?;
    let system = next_account_info(it)?;
    signer(payer)?;
    if *system.key != system_program::ID {
        return Err(ProgramError::IncorrectProgramId);
    }
    if *token.key != TOKEN_PROGRAM && *token.key != TOKEN_2022_PROGRAM {
        return Err(StakeError::WrongTokenProgram.into());
    }
    if mint.owner != token.key {
        return Err(StakeError::WrongTokenProgram.into());
    }
    let (pool_key, bump) = Pubkey::find_program_address(&[POOL_SEED, mint.key.as_ref()], program_id);
    let (vault_key, vault_bump) = Pubkey::find_program_address(&[VAULT_SEED, mint.key.as_ref()], program_id);
    if pool_key != *pool_info.key || vault_key != *vault.key {
        return Err(StakeError::WrongAddress.into());
    }
    check_mint(&mint.try_borrow_data()?, token.key, &pool_key)?;

    create_at(payer, pool_info, system, POOL_LEN, program_id, &[POOL_SEED, mint.key.as_ref(), &[bump]])?;
    create_at(payer, vault, system, TOKEN_ACCOUNT_LEN, token.key, &[VAULT_SEED, mint.key.as_ref(), &[vault_bump]])?;
    // InitializeAccount3: the vault belongs to the pool
    let mut data = vec![18u8];
    data.extend_from_slice(pool_key.as_ref());
    invoke(
        &Instruction { program_id: *token.key, accounts: vec![AccountMeta::new(*vault.key, false), AccountMeta::new_readonly(*mint.key, false)], data },
        &[vault.clone(), mint.clone()],
    )?;

    let account = PoolAccount { bump, vault_bump, mint: *mint.key, token_program: *token.key, pool: Pool::new(Clock::get()?.unix_timestamp) };
    account.pack(&mut pool_info.try_borrow_mut_data()?);
    Ok(())
}

/// 1 · Settle: [pool (writable)]. Anyone may call it; it settles up to 64 finished epochs.
fn settle(program_id: &Pubkey, accounts: &[AccountInfo]) -> ProgramResult {
    let pool_info = next_account_info(&mut accounts.iter())?;
    let mut pool = load_pool(program_id, pool_info)?;
    pool.pool.settle(Clock::get()?.unix_timestamp, MAX_SETTLE_STEPS).map_err(rule)?;
    pool.pack(&mut pool_info.try_borrow_mut_data()?);
    Ok(())
}

/// 2 · Stake(amount): [owner (signer, writable), pool (writable), stake (writable), vault (writable),
///                     owner's coin account (writable), mint, token program, system program]
fn stake(program_id: &Pubkey, accounts: &[AccountInfo], amount: u64) -> ProgramResult {
    let it = &mut accounts.iter();
    let owner = next_account_info(it)?;
    let pool_info = next_account_info(it)?;
    let stake_info = next_account_info(it)?;
    let vault = next_account_info(it)?;
    let source = next_account_info(it)?;
    let mint = next_account_info(it)?;
    let token = next_account_info(it)?;
    let system = next_account_info(it)?;
    signer(owner)?;
    let mut pool = load_pool(program_id, pool_info)?;
    if *vault.key != vault_of(program_id, &pool)? || *mint.key != pool.mint || *source.key == *vault.key {
        return Err(StakeError::WrongAddress.into());
    }
    if *token.key != pool.token_program {
        return Err(StakeError::WrongTokenProgram.into());
    }
    let mut account = if stake_info.data_is_empty() && *stake_info.owner == system_program::ID {
        if *system.key != system_program::ID {
            return Err(ProgramError::IncorrectProgramId);
        }
        let (key, bump) = Pubkey::find_program_address(&[STAKE_SEED, pool_info.key.as_ref(), owner.key.as_ref()], program_id);
        if key != *stake_info.key {
            return Err(StakeError::WrongAddress.into());
        }
        create_at(owner, stake_info, system, STAKE_LEN, program_id, &[STAKE_SEED, pool_info.key.as_ref(), owner.key.as_ref(), &[bump]])?;
        StakeAccount { bump, pool: *pool_info.key, owner: *owner.key, stake: Stake::default() }
    } else {
        load_stake(program_id, stake_info, pool_info.key, owner.key)?
    };
    let now = caught_up(&mut pool.pool)?;
    pool.pool.stake(&mut account.stake, amount, now).map_err(rule)?;
    pool.pack(&mut pool_info.try_borrow_mut_data()?);
    account.pack(&mut stake_info.try_borrow_mut_data()?);

    let before = token_amount(vault)?;
    invoke(
        &transfer_ix(token.key, source.key, mint.key, vault.key, owner.key, amount),
        &[source.clone(), mint.clone(), vault.clone(), owner.clone()],
    )?;
    if token_amount(vault)?.checked_sub(before) != Some(amount) {
        return Err(StakeError::TransferMismatch.into());
    }
    Ok(())
}

/// 3 · Unstake(amount): [owner (signer), pool (writable), stake (writable)]
fn unstake(program_id: &Pubkey, accounts: &[AccountInfo], amount: u64) -> ProgramResult {
    let it = &mut accounts.iter();
    let owner = next_account_info(it)?;
    let pool_info = next_account_info(it)?;
    let stake_info = next_account_info(it)?;
    signer(owner)?;
    let mut pool = load_pool(program_id, pool_info)?;
    let mut account = load_stake(program_id, stake_info, pool_info.key, owner.key)?;
    let now = caught_up(&mut pool.pool)?;
    pool.pool.unstake(&mut account.stake, amount, now).map_err(rule)?;
    pool.pack(&mut pool_info.try_borrow_mut_data()?);
    account.pack(&mut stake_info.try_borrow_mut_data()?);
    Ok(())
}

/// 4 · Withdraw: [owner (signer), pool (writable), stake (writable), vault (writable),
///                coin account to receive (writable), mint, token program]
fn withdraw(program_id: &Pubkey, accounts: &[AccountInfo]) -> ProgramResult {
    let it = &mut accounts.iter();
    let owner = next_account_info(it)?;
    let pool_info = next_account_info(it)?;
    let stake_info = next_account_info(it)?;
    let vault = next_account_info(it)?;
    let dest = next_account_info(it)?;
    let mint = next_account_info(it)?;
    let token = next_account_info(it)?;
    signer(owner)?;
    let mut pool = load_pool(program_id, pool_info)?;
    let mut account = load_stake(program_id, stake_info, pool_info.key, owner.key)?;
    if *vault.key != vault_of(program_id, &pool)? || *mint.key != pool.mint || *dest.key == *vault.key {
        return Err(StakeError::WrongAddress.into());
    }
    if *token.key != pool.token_program {
        return Err(StakeError::WrongTokenProgram.into());
    }
    let now = caught_up(&mut pool.pool)?;
    let amount = pool.pool.withdraw(&mut account.stake, now).map_err(rule)?;
    pool.pack(&mut pool_info.try_borrow_mut_data()?);
    account.pack(&mut stake_info.try_borrow_mut_data()?);

    let before = token_amount(vault)?;
    invoke_signed(
        &transfer_ix(token.key, vault.key, mint.key, dest.key, pool_info.key, amount),
        &[vault.clone(), mint.clone(), dest.clone(), pool_info.clone()],
        &[&[POOL_SEED, pool.mint.as_ref(), &[pool.bump]]],
    )?;
    let after = token_amount(vault)?;
    // the vault paid out exactly this, and still holds every other staker's coins
    if before.checked_sub(after) != Some(amount) || after < pool.pool.principal {
        return Err(StakeError::TransferMismatch.into());
    }
    Ok(())
}

/// 5 · Claim: [owner (signer), pool (writable), stake (writable), mint (writable),
///             coin account to receive (writable), token program]
fn claim(program_id: &Pubkey, accounts: &[AccountInfo]) -> ProgramResult {
    let it = &mut accounts.iter();
    let owner = next_account_info(it)?;
    let pool_info = next_account_info(it)?;
    let stake_info = next_account_info(it)?;
    let mint = next_account_info(it)?;
    let dest = next_account_info(it)?;
    let token = next_account_info(it)?;
    signer(owner)?;
    let mut pool = load_pool(program_id, pool_info)?;
    let mut account = load_stake(program_id, stake_info, pool_info.key, owner.key)?;
    if *mint.key != pool.mint {
        return Err(StakeError::WrongAddress.into());
    }
    if *token.key != pool.token_program {
        return Err(StakeError::WrongTokenProgram.into());
    }
    let now = caught_up(&mut pool.pool)?;
    let amount = pool.pool.claim(&mut account.stake, now).map_err(rule)?;
    pool.pack(&mut pool_info.try_borrow_mut_data()?);
    account.pack(&mut stake_info.try_borrow_mut_data()?);
    invoke_signed(
        &mint_ix(token.key, mint.key, dest.key, pool_info.key, amount),
        &[mint.clone(), dest.clone(), pool_info.clone()],
        &[&[POOL_SEED, pool.mint.as_ref(), &[pool.bump]]],
    )
}

pub fn process_instruction(program_id: &Pubkey, accounts: &[AccountInfo], data: &[u8]) -> ProgramResult {
    let amount = |data: &[u8]| -> Result<u64, ProgramError> {
        if data.len() != 9 {
            return Err(ProgramError::InvalidInstructionData);
        }
        Ok(u64::from_le_bytes(data[1..9].try_into().unwrap()))
    };
    match data.first() {
        Some(0) if data.len() == 1 => initialize(program_id, accounts),
        Some(1) if data.len() == 1 => settle(program_id, accounts),
        Some(2) => stake(program_id, accounts, amount(data)?),
        Some(3) => unstake(program_id, accounts, amount(data)?),
        Some(4) if data.len() == 1 => withdraw(program_id, accounts),
        Some(5) if data.len() == 1 => claim(program_id, accounts),
        _ => Err(ProgramError::InvalidInstructionData),
    }
}

#[cfg(not(feature = "no-entrypoint"))]
solana_program::entrypoint!(process_instruction);

#[cfg(test)]
mod tests {
    use super::*;

    fn mint_bytes(authority: Option<Pubkey>, supply: u64, decimals: u8, freeze: Option<Pubkey>) -> Vec<u8> {
        let mut data = vec![0u8; MINT_LEN];
        if let Some(key) = authority {
            data[0] = 1;
            data[4..36].copy_from_slice(key.as_ref());
        }
        data[36..44].copy_from_slice(&supply.to_le_bytes());
        data[44] = decimals;
        data[45] = 1;
        if let Some(key) = freeze {
            data[46] = 1;
            data[50..82].copy_from_slice(key.as_ref());
        }
        data
    }

    fn with_extensions(mut data: Vec<u8>, records: &[(u16, usize)], tail: usize) -> Vec<u8> {
        data.resize(TOKEN_ACCOUNT_LEN, 0);
        data.push(1);
        for (kind, len) in records {
            data.extend_from_slice(&kind.to_le_bytes());
            data.extend_from_slice(&(*len as u16).to_le_bytes());
            data.extend(std::iter::repeat(7u8).take(*len));
        }
        data.extend(std::iter::repeat(0u8).take(tail));
        data
    }

    #[test]
    fn only_a_fresh_coin_minted_by_the_pool_is_accepted() {
        let pool = Pubkey::new_unique();
        let good = mint_bytes(Some(pool), math::GENESIS_UNITS, 9, None);
        assert_eq!(check_mint(&good, &TOKEN_PROGRAM, &pool), Ok(()));
        assert_eq!(check_mint(&good, &TOKEN_2022_PROGRAM, &pool), Ok(()));
        assert_eq!(check_mint(&mint_bytes(Some(Pubkey::new_unique()), math::GENESIS_UNITS, 9, None), &TOKEN_PROGRAM, &pool), Err(StakeError::MintAuthorityNotPool));
        assert_eq!(check_mint(&mint_bytes(None, math::GENESIS_UNITS, 9, None), &TOKEN_PROGRAM, &pool), Err(StakeError::MintAuthorityNotPool));
        assert_eq!(check_mint(&mint_bytes(Some(pool), math::GENESIS_UNITS + 1, 9, None), &TOKEN_PROGRAM, &pool), Err(StakeError::MintNotGenesis));
        assert_eq!(check_mint(&mint_bytes(Some(pool), math::GENESIS_UNITS, 6, None), &TOKEN_PROGRAM, &pool), Err(StakeError::MintNotGenesis));
        assert_eq!(check_mint(&mint_bytes(Some(pool), math::GENESIS_UNITS, 9, Some(pool)), &TOKEN_PROGRAM, &pool), Err(StakeError::MintCanBeFrozen));
        assert_eq!(check_mint(&good[..50], &TOKEN_PROGRAM, &pool), Err(StakeError::MintNotGenesis));
    }

    #[test]
    fn only_name_and_picture_extensions_are_accepted() {
        let pool = Pubkey::new_unique();
        let base = || mint_bytes(Some(pool), math::GENESIS_UNITS, 9, None);
        assert_eq!(check_mint(&with_extensions(base(), &[(18, 64), (19, 120)], 0), &TOKEN_2022_PROGRAM, &pool), Ok(()));
        assert_eq!(check_mint(&with_extensions(base(), &[(18, 64)], 40), &TOKEN_2022_PROGRAM, &pool), Ok(()));
        // transfer fee, permanent delegate, transfer hook, frozen by default, non-transferable, confidential, close authority, pausable
        for kind in [1u16, 3, 4, 6, 9, 10, 12, 14, 16, 17, 20, 22, 24, 26] {
            assert_eq!(check_mint(&with_extensions(base(), &[(18, 64), (kind, 32)], 0), &TOKEN_2022_PROGRAM, &pool), Err(StakeError::MintExtensionRefused), "{kind}");
        }
        // extensions on the old token program, a record running past the end, and data hidden after the end marker
        assert_eq!(check_mint(&with_extensions(base(), &[(18, 64)], 0), &TOKEN_PROGRAM, &pool), Err(StakeError::MintExtensionRefused));
        let mut cut = with_extensions(base(), &[(18, 64)], 0);
        cut.truncate(cut.len() - 5);
        assert_eq!(check_mint(&cut, &TOKEN_2022_PROGRAM, &pool), Err(StakeError::MintExtensionRefused));
        let mut hidden = with_extensions(base(), &[(18, 64)], 40);
        let last = hidden.len() - 1;
        hidden[last] = 12;
        assert_eq!(check_mint(&hidden, &TOKEN_2022_PROGRAM, &pool), Err(StakeError::MintExtensionRefused));
        let mut not_a_mint = with_extensions(base(), &[(18, 64)], 0);
        not_a_mint[TOKEN_ACCOUNT_LEN] = 2;
        assert_eq!(check_mint(&not_a_mint, &TOKEN_2022_PROGRAM, &pool), Err(StakeError::MintExtensionRefused));
    }

    #[test]
    fn accounts_round_trip() {
        let pool = PoolAccount {
            bump: 254, vault_bump: 253, mint: Pubkey::new_unique(), token_program: TOKEN_2022_PROGRAM,
            pool: Pool { start_ts: -5, epoch: 9, supply: 10, total_active: 11, activating: 12, deactivating: 13, acc: u128::MAX - 3, issued: 14, minted: 15, principal: 16 },
        };
        let mut data = vec![0u8; POOL_LEN];
        pool.pack(&mut data);
        let back = PoolAccount::unpack(&data).unwrap();
        assert_eq!((back.bump, back.vault_bump, back.mint, back.token_program, back.pool), (pool.bump, pool.vault_bump, pool.mint, pool.token_program, pool.pool));
        let stake = StakeAccount {
            bump: 2, pool: Pubkey::new_unique(), owner: Pubkey::new_unique(),
            stake: Stake { active: 1, snap: 2, pending: 3, pending_epoch: 4, pending_acc: u128::MAX, cooling: 5, cooling_epoch: 6, cooling_reward: 7, withdrawable: 8, owed: 9 },
        };
        let mut data = vec![0u8; STAKE_LEN];
        stake.pack(&mut data);
        let back = StakeAccount::unpack(&data).unwrap();
        assert_eq!((back.bump, back.pool, back.owner, back.stake), (stake.bump, stake.pool, stake.owner, stake.stake));
        assert!(PoolAccount::unpack(&data).is_err());
        assert!(StakeAccount::unpack(&vec![0u8; STAKE_LEN]).is_err());
    }
}
