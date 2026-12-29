//! Files and folders that only you can read, and random numbers.
use std::{
    fs::{self, File, OpenOptions},
    io,
    path::Path,
};

/// Makes the folder, and those above it, if it is not there.
///
/// On Windows the folder for settings lies in your own profile, which the system keeps closed for other people, and everything in it takes that over.
pub fn make(at: &Path) -> io::Result<()> {
    let mut how = fs::DirBuilder::new();
    how.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut how, 0o700);
    how.create(at)
}

/// The same, and one that is there already is closed for others too.
pub fn folder(at: &Path) -> io::Result<()> {
    make(at)?;
    #[cfg(unix)]
    fs::set_permissions(at, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    Ok(())
}

/// A new file. If there is one with that name already it fails.
pub fn create(at: &Path) -> io::Result<File> {
    let mut how = OpenOptions::new();
    how.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut how, 0o600);
    how.open(at)
}

/// Numbers that nobody can guess.
pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("this computer has no random numbers");
    bytes
}

/// 32 letters that nobody can guess.
pub fn word() -> String {
    random::<16>().iter().map(|b| format!("{b:02x}")).collect()
}
