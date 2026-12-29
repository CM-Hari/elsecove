//! Words that nobody can guess.
use base::machine::{Fault, Kind};

/// 128 random bits.
pub fn word() -> Result<String, Fault> {
    let mut bits = [0u8; 16];
    getrandom::fill(&mut bits).map_err(|_| Fault::new(Kind::Other, "this computer gives no random numbers"))?;
    Ok(bits.iter().map(|b| format!("{b:02x}")).collect())
}
