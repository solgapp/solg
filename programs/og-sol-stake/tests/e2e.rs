//! The whole program run against Solana's real token programs in a local bank: no network, no real money.
use og_sol_stake::{
    math::{epoch_issuance, EPOCH_SECONDS, GENESIS_UNITS},
    process_instruction, PoolAccount, StakeAccount, StakeError, POOL_SEED, STAKE_SEED, TOKEN_2022_PROGRAM, TOKEN_PROGRAM, VAULT_SEED,
};
use solana_program_test::{processor, BanksClientError, ProgramTest, ProgramTestContext};
use solana_sdk::{
    clock::Clock,
    instruction::{AccountMeta, Instruction, InstructionError},
    pubkey::Pubkey,
    signature::{Keypair, Signer},
    system_instruction, system_program,
    transaction::{Transaction, TransactionError},
};

const COIN: u64 = 1_000_000_000;

struct World {
    ctx: ProgramTestContext,
    program: Pubkey,
    token: Pubkey,
}

fn custom(result: Result<(), BanksClientError>) -> Option<u32> {
    match result {
        Err(BanksClientError::TransactionError(TransactionError::InstructionError(_, InstructionError::Custom(code)))) => Some(code),
        Err(other) => panic!("unexpected failure: {other:?}"),
        Ok(()) => None,
    }
}

impl World {
    async fn new(token: Pubkey) -> Self {
        let program = Pubkey::new_unique();
        // OG_STAKE_SBF=1 with SBF_OUT_DIR=target/deploy runs the compiled program (og_sol_stake.so) instead of the native build.
        let test = if std::env::var("OG_STAKE_SBF").is_ok() {
            let mut test = ProgramTest::new("og_sol_stake", program, None);
            test.prefer_bpf(true);
            test
        } else {
            ProgramTest::new("og_sol_stake", program, processor!(process_instruction))
        };
        World { ctx: test.start_with_context().await, program, token }
    }

    async fn send(&mut self, ixs: &[Instruction], signers: &[&Keypair]) -> Result<(), BanksClientError> {
        let hash = self.ctx.get_new_latest_blockhash().await.unwrap();
        let payer = self.ctx.payer.insecure_clone();
        let mut all: Vec<&Keypair> = vec![&payer];
        all.extend_from_slice(signers);
        let tx = Transaction::new_signed_with_payer(ixs, Some(&payer.pubkey()), &all, hash);
        self.ctx.banks_client.process_transaction(tx).await
    }

    async fn rent(&mut self, space: usize) -> u64 {
        self.ctx.banks_client.get_rent().await.unwrap().minimum_balance(space)
    }

    async fn data(&mut self, key: Pubkey) -> Vec<u8> {
        self.ctx.banks_client.get_account(key).await.unwrap().expect("account exists").data
    }

    async fn balance(&mut self, account: Pubkey) -> u64 {
        u64::from_le_bytes(self.data(account).await[64..72].try_into().unwrap())
    }

    async fn supply(&mut self, mint: Pubkey) -> u64 {
        u64::from_le_bytes(self.data(mint).await[36..44].try_into().unwrap())
    }

    async fn pass(&mut self, seconds: i64) {
        let mut clock: Clock = self.ctx.banks_client.get_sysvar().await.unwrap();
        clock.unix_timestamp += seconds;
        self.ctx.set_sysvar(&clock);
    }

    fn pool(&self, mint: Pubkey) -> Pubkey {
        Pubkey::find_program_address(&[POOL_SEED, mint.as_ref()], &self.program).0
    }
    fn vault(&self, mint: Pubkey) -> Pubkey {
        Pubkey::find_program_address(&[VAULT_SEED, mint.as_ref()], &self.program).0
    }
    fn stake_of(&self, mint: Pubkey, owner: Pubkey) -> Pubkey {
        Pubkey::find_program_address(&[STAKE_SEED, self.pool(mint).as_ref(), owner.as_ref()], &self.program).0
    }

    /// A coin with `supply` minted to a new account of the payer. Returns (mint, payer's coin account).
    async fn coin(&mut self, supply: u64, freeze: bool, extra_before_init: Option<(usize, Vec<u8>)>) -> (Pubkey, Pubkey) {
        let mint = Keypair::new();
        let me = self.ctx.payer.pubkey();
        let space = extra_before_init.as_ref().map(|(space, _)| *space).unwrap_or(82);
        let mut init = vec![20u8, 9];
        init.extend_from_slice(me.as_ref());
        if freeze {
            init.push(1);
            init.extend_from_slice(me.as_ref());
        } else {
            init.push(0);
        }
        let mut ixs = vec![system_instruction::create_account(&me, &mint.pubkey(), self.rent(space).await, space as u64, &self.token)];
        if let Some((_, data)) = extra_before_init {
            ixs.push(Instruction { program_id: self.token, accounts: vec![AccountMeta::new(mint.pubkey(), false)], data });
        }
        ixs.push(Instruction { program_id: self.token, accounts: vec![AccountMeta::new(mint.pubkey(), false)], data: init });
        self.send(&ixs, &[&mint]).await.unwrap();
        let account = self.wallet(mint.pubkey(), me).await;
        let mut data = vec![7u8];
        data.extend_from_slice(&supply.to_le_bytes());
        let mint_to = Instruction { program_id: self.token, accounts: vec![AccountMeta::new(mint.pubkey(), false), AccountMeta::new(account, false), AccountMeta::new_readonly(me, true)], data };
        self.send(&[mint_to], &[]).await.unwrap();
        (mint.pubkey(), account)
    }

    async fn wallet(&mut self, mint: Pubkey, owner: Pubkey) -> Pubkey {
        let account = Keypair::new();
        let me = self.ctx.payer.pubkey();
        let mut data = vec![18u8];
        data.extend_from_slice(owner.as_ref());
        let ixs = [
            system_instruction::create_account(&me, &account.pubkey(), self.rent(165).await, 165, &self.token),
            Instruction { program_id: self.token, accounts: vec![AccountMeta::new(account.pubkey(), false), AccountMeta::new_readonly(mint, false)], data },
        ];
        self.send(&ixs, &[&account]).await.unwrap();
        account.pubkey()
    }

    /// Hands the minting right to `to`.
    async fn hand_minting(&mut self, mint: Pubkey, to: Pubkey) {
        let mut data = vec![6u8, 0, 1];
        data.extend_from_slice(to.as_ref());
        let me = self.ctx.payer.pubkey();
        self.send(&[Instruction { program_id: self.token, accounts: vec![AccountMeta::new(mint, false), AccountMeta::new_readonly(me, true)], data }], &[]).await.unwrap();
    }

    async fn give(&mut self, mint: Pubkey, from: Pubkey, to: Pubkey, amount: u64) {
        let mut data = vec![12u8];
        data.extend_from_slice(&amount.to_le_bytes());
        data.push(9);
        let me = self.ctx.payer.pubkey();
        let ix = Instruction { program_id: self.token, accounts: vec![AccountMeta::new(from, false), AccountMeta::new_readonly(mint, false), AccountMeta::new(to, false), AccountMeta::new_readonly(me, true)], data };
        self.send(&[ix], &[]).await.unwrap();
    }

    fn initialize_ix(&self, mint: Pubkey) -> Instruction {
        Instruction {
            program_id: self.program,
            accounts: vec![
                AccountMeta::new(self.ctx.payer.pubkey(), true),
                AccountMeta::new_readonly(mint, false),
                AccountMeta::new(self.pool(mint), false),
                AccountMeta::new(self.vault(mint), false),
                AccountMeta::new_readonly(self.token, false),
                AccountMeta::new_readonly(system_program::ID, false),
            ],
            data: vec![0],
        }
    }

    fn settle_ix(&self, mint: Pubkey) -> Instruction {
        Instruction { program_id: self.program, accounts: vec![AccountMeta::new(self.pool(mint), false)], data: vec![1] }
    }

    fn stake_ix(&self, mint: Pubkey, owner: Pubkey, source: Pubkey, amount: u64) -> Instruction {
        let mut data = vec![2u8];
        data.extend_from_slice(&amount.to_le_bytes());
        Instruction {
            program_id: self.program,
            accounts: vec![
                AccountMeta::new(owner, true),
                AccountMeta::new(self.pool(mint), false),
                AccountMeta::new(self.stake_of(mint, owner), false),
                AccountMeta::new(self.vault(mint), false),
                AccountMeta::new(source, false),
                AccountMeta::new_readonly(mint, false),
                AccountMeta::new_readonly(self.token, false),
                AccountMeta::new_readonly(system_program::ID, false),
            ],
            data,
        }
    }

    fn unstake_ix(&self, mint: Pubkey, owner: Pubkey, stake: Pubkey, amount: u64, signs: bool) -> Instruction {
        let mut data = vec![3u8];
        data.extend_from_slice(&amount.to_le_bytes());
        Instruction {
            program_id: self.program,
            accounts: vec![AccountMeta::new_readonly(owner, signs), AccountMeta::new(self.pool(mint), false), AccountMeta::new(stake, false)],
            data,
        }
    }

    fn withdraw_ix(&self, mint: Pubkey, owner: Pubkey, stake: Pubkey, dest: Pubkey) -> Instruction {
        Instruction {
            program_id: self.program,
            accounts: vec![
                AccountMeta::new_readonly(owner, true),
                AccountMeta::new(self.pool(mint), false),
                AccountMeta::new(stake, false),
                AccountMeta::new(self.vault(mint), false),
                AccountMeta::new(dest, false),
                AccountMeta::new_readonly(mint, false),
                AccountMeta::new_readonly(self.token, false),
            ],
            data: vec![4],
        }
    }

    fn claim_ix(&self, mint: Pubkey, owner: Pubkey, stake: Pubkey, dest: Pubkey) -> Instruction {
        Instruction {
            program_id: self.program,
            accounts: vec![
                AccountMeta::new_readonly(owner, true),
                AccountMeta::new(self.pool(mint), false),
                AccountMeta::new(stake, false),
                AccountMeta::new(mint, false),
                AccountMeta::new(dest, false),
                AccountMeta::new_readonly(self.token, false),
            ],
            data: vec![5],
        }
    }

    async fn fund(&mut self, who: &Keypair) {
        let me = self.ctx.payer.pubkey();
        self.send(&[system_instruction::transfer(&me, &who.pubkey(), 1_000_000_000)], &[]).await.unwrap();
    }
}

#[tokio::test]
async fn a_coin_is_only_accepted_when_the_pool_is_its_sole_minter() {
    let mut w = World::new(TOKEN_2022_PROGRAM).await;

    // the creator still holds the minting right
    let (mint, _) = w.coin(GENESIS_UNITS, false, None).await;
    let ix = w.initialize_ix(mint);
    assert_eq!(custom(w.send(&[ix], &[]).await), Some(StakeError::MintAuthorityNotPool as u32));

    // not 500M
    let (mint, _) = w.coin(GENESIS_UNITS - 1, false, None).await;
    w.hand_minting(mint, w.pool(mint)).await;
    let ix = w.initialize_ix(mint);
    assert_eq!(custom(w.send(&[ix], &[]).await), Some(StakeError::MintNotGenesis as u32));

    // someone can freeze accounts
    let (mint, _) = w.coin(GENESIS_UNITS, true, None).await;
    w.hand_minting(mint, w.pool(mint)).await;
    let ix = w.initialize_ix(mint);
    assert_eq!(custom(w.send(&[ix], &[]).await), Some(StakeError::MintCanBeFrozen as u32));

    // a permanent delegate could take staked coins out of the vault
    let mut delegate = vec![35u8];
    delegate.extend_from_slice(w.ctx.payer.pubkey().as_ref());
    let (mint, _) = w.coin(GENESIS_UNITS, false, Some((202, delegate))).await;
    w.hand_minting(mint, w.pool(mint)).await;
    let ix = w.initialize_ix(mint);
    assert_eq!(custom(w.send(&[ix], &[]).await), Some(StakeError::MintExtensionRefused as u32));

    // a good coin, even after someone sent lamports to the pool's address to block it; and only once
    let (mint, _) = w.coin(GENESIS_UNITS, false, None).await;
    w.hand_minting(mint, w.pool(mint)).await;
    let me = w.ctx.payer.pubkey();
    let grief = [system_instruction::transfer(&me, &w.pool(mint), 1_000_000), system_instruction::transfer(&me, &w.vault(mint), 1_000_000)];
    w.send(&grief, &[]).await.unwrap();
    let ix = w.initialize_ix(mint);
    w.send(&[ix.clone()], &[]).await.unwrap();
    assert_eq!(custom(w.send(&[ix], &[]).await), Some(StakeError::AlreadyInitialized as u32));
    let pool = PoolAccount::unpack(&w.data(w.pool(mint)).await).unwrap();
    assert_eq!((pool.mint, pool.token_program, pool.pool.supply, pool.pool.epoch), (mint, TOKEN_2022_PROGRAM, GENESIS_UNITS, 0));
}

async fn full_life(token: Pubkey) {
    let mut w = World::new(token).await;
    let (mint, treasury) = w.coin(GENESIS_UNITS, false, None).await;
    w.hand_minting(mint, w.pool(mint)).await;
    let ix = w.initialize_ix(mint);
    w.send(&[ix], &[]).await.unwrap();

    let (a, b) = (Keypair::new(), Keypair::new());
    w.fund(&a).await;
    w.fund(&b).await;
    let a_coins = w.wallet(mint, a.pubkey()).await;
    let b_coins = w.wallet(mint, b.pubkey()).await;
    w.give(mint, treasury, a_coins, 1000 * COIN).await;
    w.give(mint, treasury, b_coins, 3000 * COIN).await;
    let (a_stake, b_stake) = (w.stake_of(mint, a.pubkey()), w.stake_of(mint, b.pubkey()));
    let vault = w.vault(mint);

    // epoch 0: A stakes 1,000 coins. Nothing is minted for a stake's first epoch.
    let ix = w.stake_ix(mint, a.pubkey(), a_coins, 1000 * COIN);
    w.send(&[ix], &[&a]).await.unwrap();
    assert_eq!(w.balance(vault).await, 1000 * COIN);
    assert_eq!(w.balance(a_coins).await, 0);
    let ix = w.claim_ix(mint, a.pubkey(), a_stake, a_coins);
    assert_eq!(custom(w.send(&[ix], &[&a]).await), Some(StakeError::NothingToClaim as u32));

    // epoch 2: epoch 1 is finished and A was its only staker, so A gets all of it, newly minted
    w.pass(2 * EPOCH_SECONDS).await;
    let first = epoch_issuance(GENESIS_UNITS, 1);
    let ix = w.claim_ix(mint, a.pubkey(), a_stake, a_coins);
    w.send(&[ix], &[&a]).await.unwrap();
    assert_eq!(w.balance(a_coins).await, first);
    assert_eq!(w.supply(mint).await, GENESIS_UNITS + first);
    let ix = w.claim_ix(mint, a.pubkey(), a_stake, a_coins);
    assert_eq!(custom(w.send(&[ix], &[&a]).await), Some(StakeError::NothingToClaim as u32));

    // nobody can mint on their own: the pool is the only minter
    let mut data = vec![7u8];
    data.extend_from_slice(&1u64.to_le_bytes());
    let me = w.ctx.payer.pubkey();
    let sneak = Instruction { program_id: token, accounts: vec![AccountMeta::new(mint, false), AccountMeta::new(a_coins, false), AccountMeta::new_readonly(me, true)], data };
    assert!(w.send(&[sneak], &[]).await.is_err());

    // epoch 2: B stakes 3,000 and A unstakes everything. A cannot withdraw before the epoch ends.
    let ix = w.stake_ix(mint, b.pubkey(), b_coins, 3000 * COIN);
    w.send(&[ix], &[&b]).await.unwrap();
    let ix = w.unstake_ix(mint, a.pubkey(), a_stake, 1000 * COIN, true);
    w.send(&[ix], &[&a]).await.unwrap();
    let ix = w.withdraw_ix(mint, a.pubkey(), a_stake, a_coins);
    assert_eq!(custom(w.send(&[ix], &[&a]).await), Some(StakeError::NothingToWithdraw as u32));

    // B cannot touch A's stake, and A's stake cannot be moved without A's signature
    let ix = w.withdraw_ix(mint, b.pubkey(), a_stake, b_coins);
    assert_eq!(custom(w.send(&[ix], &[&b]).await), Some(StakeError::WrongAddress as u32));
    let ix = w.claim_ix(mint, b.pubkey(), a_stake, b_coins);
    assert_eq!(custom(w.send(&[ix], &[&b]).await), Some(StakeError::WrongAddress as u32));
    let ix = w.unstake_ix(mint, a.pubkey(), a_stake, 1, false);
    assert!(matches!(
        w.send(&[ix], &[]).await,
        Err(BanksClientError::TransactionError(TransactionError::InstructionError(_, InstructionError::MissingRequiredSignature)))
    ));

    // epoch 3: A takes the 1,000 back and is paid for epoch 2; B, who joined in epoch 2, has earned nothing yet
    w.pass(EPOCH_SECONDS).await;
    let second = epoch_issuance(GENESIS_UNITS + first, 2);
    let ix = w.withdraw_ix(mint, a.pubkey(), a_stake, a_coins);
    w.send(&[ix], &[&a]).await.unwrap();
    let ix = w.claim_ix(mint, a.pubkey(), a_stake, a_coins);
    w.send(&[ix], &[&a]).await.unwrap();
    assert_eq!(w.balance(a_coins).await, first + 1000 * COIN + second);
    assert_eq!(w.balance(vault).await, 3000 * COIN);
    let ix = w.claim_ix(mint, b.pubkey(), b_stake, b_coins);
    assert_eq!(custom(w.send(&[ix], &[&b]).await), Some(StakeError::NothingToClaim as u32));
    let ix = w.withdraw_ix(mint, a.pubkey(), a_stake, a_coins);
    assert_eq!(custom(w.send(&[ix], &[&a]).await), Some(StakeError::NothingToWithdraw as u32));

    // 70 epochs later the pool is too far behind for one step: actions wait until anyone settles it
    w.pass(70 * EPOCH_SECONDS).await;
    let ix = w.claim_ix(mint, b.pubkey(), b_stake, b_coins);
    assert_eq!(custom(w.send(&[ix], &[&b]).await), Some(StakeError::SettleFirst as u32));
    let ix = w.settle_ix(mint);
    w.send(&[ix], &[]).await.unwrap();
    let ix = w.claim_ix(mint, b.pubkey(), b_stake, b_coins);
    w.send(&[ix], &[&b]).await.unwrap();

    // the books: minted = claimed, never more than issued, and the coin's real supply is genesis + minted
    let pool = PoolAccount::unpack(&w.data(w.pool(mint)).await).unwrap().pool;
    let b_paid = w.balance(b_coins).await;
    assert_eq!(pool.epoch, 73);
    assert_eq!(pool.minted, first + second + b_paid);
    assert!(pool.minted <= pool.issued && pool.issued - pool.minted < 1_000_000);
    assert_eq!(w.supply(mint).await, GENESIS_UNITS + pool.minted);
    assert_eq!(pool.supply, GENESIS_UNITS + pool.issued);
    assert_eq!((pool.principal, pool.total_active), (3000 * COIN, 3000 * COIN));
    let stake = StakeAccount::unpack(&w.data(b_stake).await).unwrap();
    assert_eq!((stake.owner, stake.stake.active, stake.stake.owed), (b.pubkey(), 3000 * COIN, 0));
}

#[tokio::test]
async fn full_life_on_token_2022() {
    full_life(TOKEN_2022_PROGRAM).await;
}

#[tokio::test]
async fn full_life_on_the_original_token_program() {
    full_life(TOKEN_PROGRAM).await;
}
