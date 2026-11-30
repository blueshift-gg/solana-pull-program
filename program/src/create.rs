use crate::events::emit;
use crate::helpers::create_pda;
use crate::state::{profile, Mandate};
use pinocchio::log::sol_log;
use pinocchio::{account_info::AccountInfo, program_error::ProgramError, ProgramResult};
use pull_core::{constants::*, errors::PullError, terms::Terms};

/// # Create
///
/// Put a mandate on chain: a standing permission its spender uses with `Pull`.
/// Its authority is the signer, and only a transaction it signs creates one,
/// so closing it is final.
///
/// > Check the authority has not invalidated since it signed
/// > Take the next number from the authority's profile
/// > Create the Mandate PDA for that number
/// > Copy the terms after its header
///
/// Accounts:
///
/// 1. authority:       [signer]
/// 2. payer:           [signer, mut]   funds the rent; refunded by `Close`
/// 3. profile:         [mut]           the authority's
/// 4. mandate:         [mut]           PDA [MANDATE_SEED, authority, index]
/// 5. system_program:  [executable]
/// 6. engine:                          event signer
/// 7. program:         [executable]    this program, for the event CPI
///
/// Parameters:
/// 1. stale: u64,      // the profile's `stale` when the authority signed
/// 2. terms: [u8],     // TERMS_LEN bytes, or TERMS_LEN + IN_LEN with `in`
///
/// Account Checks:
/// - Authority: signer
/// - Profile: writable; the authority's, checked in process
/// - Mandate: writable; the PDA for the next number, checked in process
/// - Payer: signer, checked in process
/// - SystemProgram, Engine, Program: no need to check since the CPIs fail otherwise
///
/// Instruction Checks:
/// - Terms: well-formed and valid
///
/// Event Data:
/// - discriminator: u8, (255u8, 0u8)
/// - mandate: Pubkey,
/// - authority: Pubkey,
pub struct Create<'a> {
    pub authority: &'a AccountInfo,
    pub payer: &'a AccountInfo,
    pub profile: &'a AccountInfo,
    pub mandate: &'a AccountInfo,
    pub engine: &'a AccountInfo,
    pub program: &'a AccountInfo,
    pub stale: u64,
    pub bytes: &'a [u8],
}

impl<'a> TryFrom<(&'a [u8], &'a [AccountInfo])> for Create<'a> {
    type Error = ProgramError;

    fn try_from((data, accounts): (&'a [u8], &'a [AccountInfo])) -> Result<Self, Self::Error> {
        sol_log("Create");

        let [authority, payer, profile, mandate, _system_program, engine, program] = accounts
        else {
            return Err(ProgramError::NotEnoughAccountKeys);
        };

        // Instruction Checks
        let Some((stale, bytes)) = data.split_first_chunk::<8>() else {
            return Err(ProgramError::InvalidInstructionData);
        };
        Terms::decode(bytes)?;

        // Account Checks
        if !authority.is_signer() {
            return Err(PullError::NotSigner.into());
        }
        if !profile.is_writable() || !mandate.is_writable() {
            return Err(PullError::NotMutable.into());
        }

        Ok(Self {
            authority,
            payer,
            profile,
            mandate,
            engine,
            program,
            stale: u64::from_le_bytes(*stale),
            bytes,
        })
    }
}

impl<'a> Create<'a> {
    pub const DISCRIMINATOR: u8 = 0;

    pub fn process(&mut self) -> ProgramResult {
        let authority = self.authority.key();

        // Signed before an `Invalidate`, whatever number it names, it is void:
        // `Invalidate` always raises `stale`
        let profile = profile(self.profile, authority)?;
        if profile.stale() != self.stale {
            return Err(PullError::Stale.into());
        }

        // The mandate takes the next number, and must be the PDA for it
        let index = profile
            .mandates()
            .checked_add(1)
            .ok_or(PullError::Overflow)?;
        profile.set_mandates(index);
        let index_bytes = index.to_le_bytes();
        let seeds: [&[u8]; 3] = [MANDATE_SEED, authority, &index_bytes];

        // Create it and copy the terms after the header
        let len = MANDATE_LEN + self.bytes.len();
        create_pda(self.payer, self.mandate, len, &seeds)?;
        // SAFETY: the account was just created with `len` bytes, and nothing else borrows it.
        let data = unsafe { self.mandate.borrow_mut_data_unchecked() };
        data[MANDATE_LEN..len].copy_from_slice(self.bytes);
        // SAFETY: `data` holds at least the header; all fields have alignment 1.
        let mandate = unsafe { Mandate::from_bytes_unchecked_mut(data) };
        mandate.tag = MANDATE_TAG;
        mandate.authority = *authority;
        mandate.payer = *self.payer.key();
        mandate.set_index(index);
        emit(
            self.engine,
            self.program,
            Self::DISCRIMINATOR,
            &[self.mandate.key(), authority],
        )
    }
}
