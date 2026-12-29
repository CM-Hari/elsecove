//! Checks that a profile leaves nothing on this Mac once it is forgotten: ./dev run -p engine --example forget
use engine::{Pinned, Profile, Site, View, later, quit, run};
use std::{cell::RefCell, path::PathBuf, rc::Rc, time::Duration};

fn main() {
    let id: [u8; 16] = *b"forget-me-please";
    let text: String = id.iter().map(|b| format!("{b:02x}")).collect();
    let at = PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library/WebKit/forget/WebsiteDataStore");
    let there = move || std::fs::read_dir(&at).is_ok_and(|all| all.flatten().any(|e| e.file_name().to_string_lossy().replace('-', "").to_lowercase() == text));
    run(true, move |main| {
        let profile = Profile::lasting(main, id);
        let view = View::page(
            main,
            &Site { profile: &profile, script: None, teller: None, guard: None, own: None, may: Rc::new(|_| Ok(())), calls: false },
            Rc::new(|_| {}),
        );
        view.load("https://example.com/");
        let open: Pinned<&'static RefCell<Option<(View, Profile)>>> = Pinned::new(main, Box::leak(Box::new(RefCell::new(Some((view, profile))))));
        later(Duration::from_secs(3), move |main| {
            let there = there.clone();
            println!("kept something: {}", there());
            open.get(main).borrow_mut().take();
            Profile::forget(main, id, move |done| {
                let good = done.is_ok() && !there();
                println!("{} {done:?}, still there: {}", if good { "GOOD" } else { "BAD" }, there());
                later(Duration::ZERO, quit);
            });
        });
    });
}
