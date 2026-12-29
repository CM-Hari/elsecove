//! The private folder for ssh's control socket. Whoever can open that socket has full access to the server, so nobody else may look inside.
use crate::held;
use std::{
    collections::BTreeSet,
    hash::{BuildHasher, RandomState},
    io,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    sync::Mutex,
};

/// A Unix socket's path has room for 104 bytes on a Mac. The socket's name takes 12 of them, and ssh adds 17 more while it makes it.
const LONGEST: usize = 104 - 1 - 12 - 17;

static ALL: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

/// For an app that leaves without dropping anything.
pub fn remove_all() {
    for path in &*held(&ALL) {
        let _ = std::fs::remove_dir_all(path);
    }
}

pub struct Folder(PathBuf);

impl Folder {
    pub fn new() -> io::Result<Self> {
        Self::within(&std::env::temp_dir())
    }

    fn within(usual: &Path) -> io::Result<Self> {
        let mut last = io::Error::from(io::ErrorKind::AlreadyExists);
        for i in 0..20u32 {
            let name = format!("sb-{:08x}", RandomState::new().hash_one(i) as u32);
            let usual = usual.join(&name);
            let path = if fits(&usual) { usual } else { Path::new("/tmp").join(&name) };
            // It fails if anything has this name already, so nobody can prepare a folder for us.
            match std::fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => {
                    held(&ALL).insert(path.clone());
                    return Ok(Self(path));
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => last = e,
                Err(e) => return Err(e),
            }
        }
        Err(last)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn remove(&self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// ssh gives % and $ in this path a meaning of its own.
fn fits(path: &Path) -> bool {
    path.to_str().is_some_and(|p| p.len() <= LONGEST && !p.contains(['%', '$']))
}

impl Drop for Folder {
    fn drop(&mut self) {
        self.remove();
        held(&ALL).remove(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn it_is_private_short_and_gone_afterwards() {
        let deep = std::env::temp_dir().join("x".repeat(60));
        for usual in [std::env::temp_dir(), deep, PathBuf::from("/tmp/100%"), PathBuf::from("/tmp/$HOME")] {
            let folder = Folder::within(&usual).unwrap();
            let path = folder.path().to_owned();
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o700);
            assert!(path.as_os_str().len() <= LONGEST);
            std::fs::write(path.join("c0"), "").unwrap();
            drop(folder);
            assert!(!path.exists());
        }
    }
}
