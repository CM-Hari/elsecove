//! The comments you leave on parts of a page. They stay in a file on this computer that only your account can read, and AI tools read them.
//! Only the person can write a comment, change it or call it done. An AI tool can say how far it is and add a reply.
use crate::{history::now, private};
use serde_json::{Map, Value, json};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use tokio::sync::watch;

const MOST: usize = 500;
/// Finished comments go after 30 days.
const KEEP: f64 = 30. * 864e5;
const REPLIES: usize = 40;

/// What the person reads for a status.
pub fn state_of(status: &str) -> &'static str {
    match status {
        "working" => "being worked on",
        "check" => "needs a check",
        "question" => "waiting for an answer",
        "done" => "done",
        _ => "open",
    }
}

pub struct Notes {
    folder: PathBuf,
    /// As they are in the file. Fields that this version does not know stay as they are.
    pub list: Vec<Value>,
    next: u64,
    pub rev: u64,
    /// How often the person wrote something.
    pub said: u64,
    news: watch::Sender<u64>,
}

fn id_of(n: &Value) -> u64 {
    n["id"].as_u64().unwrap_or(0)
}

impl Notes {
    pub fn open(folder: &Path) -> Self {
        let folder = folder.join("comments");
        if let Err(e) = private::folder(&folder) {
            eprintln!("Comments cannot be kept: {e}");
        }
        let kept: Value = fs::read(folder.join("comments.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let list: Vec<Value> = kept["list"].as_array().into_iter().flatten().filter(|n| id_of(n) > 0).cloned().collect();
        let next = kept["next"].as_u64().unwrap_or_else(|| list.iter().map(id_of).max().unwrap_or(0) + 1);
        let mut notes = Self { folder, list, next, rev: 1, said: 0, news: watch::Sender::new(0) };
        let when = |n: &Value| n["finished"].as_f64().or_else(|| n["at"].as_f64()).unwrap_or(0.);
        notes.clear_if(|n| n["status"] == "done" && now() - when(n) > KEEP);
        notes
    }

    fn save(&mut self) {
        self.rev += 1;
        if let Err(e) = self.write() {
            eprintln!("The comments could not be saved: {e}");
        }
        self.news.send_replace(self.rev);
    }

    fn write(&self) -> io::Result<()> {
        let (file, new) = (self.folder.join("comments.json"), self.folder.join("comments.json.new"));
        let mut text = Vec::new();
        let mut out = serde_json::Serializer::with_formatter(&mut text, serde_json::ser::PrettyFormatter::with_indent(b" "));
        serde::Serialize::serialize(&json!({ "next": self.next, "list": self.list }), &mut out)?;
        keep(&new, &text)?;
        fs::rename(new, file)
    }

    fn shot(&self, id: u64) -> PathBuf {
        self.folder.join(format!("{id}.jpg"))
    }

    fn drop_one(&mut self, id: u64) {
        self.list.retain(|n| id_of(n) != id);
        let _ = fs::remove_file(self.shot(id));
    }

    pub fn get(&self, id: u64) -> Option<&Value> {
        self.list.iter().find(|n| id_of(n) == id)
    }

    /// How many are not done.
    pub fn waiting(&self) -> usize {
        self.list.iter().filter(|n| n["status"] != "done").count()
    }

    pub fn picture(&self, id: u64) -> Option<Vec<u8>> {
        self.get(id).and_then(|_| fs::read(self.shot(id)).ok())
    }

    /// Changes whenever something about the comments does.
    pub fn news(&self) -> watch::Receiver<u64> {
        self.news.subscribe()
    }

    // ---- for the person ----
    pub fn add(&mut self, note: Map<String, Value>, picture: Option<&[u8]>) -> u64 {
        let id = self.next;
        self.next += 1;
        let picture = picture.is_some_and(|p| keep(&self.shot(id), p).is_ok());
        let mut n = json!({ "id": id, "at": now() as u64, "status": "open", "replies": [] });
        if let Some(all) = n.as_object_mut() {
            all.extend(note);
            all.insert("picture".into(), picture.into());
        }
        self.list.push(n);
        while self.list.len() > MOST {
            let old = id_of(self.list.iter().find(|n| n["status"] == "done").unwrap_or(&self.list[0]));
            self.drop_one(old);
        }
        self.said += 1;
        self.save();
        id
    }

    fn change(&mut self, id: u64, said: bool, f: impl FnOnce(&mut Map<String, Value>)) -> bool {
        let Some(n) = self.list.iter_mut().find(|n| id_of(n) == id).and_then(Value::as_object_mut) else { return false };
        f(n);
        self.said += u64::from(said);
        self.save();
        true
    }

    pub fn edit(&mut self, id: u64, comment: &str) {
        self.change(id, true, |n| {
            n.insert("comment".into(), comment.into());
            n.insert("status".into(), "open".into());
        });
    }

    pub fn mark(&mut self, id: u64, done: bool) {
        self.change(id, !done, |n| {
            n.insert("status".into(), if done { "done" } else { "open" }.into());
            if done {
                n.insert("finished".into(), json!(now() as u64));
            } else {
                n.shift_remove("finished");
            }
        });
    }

    pub fn answer(&mut self, id: u64, text: &str) {
        self.change(id, true, |n| {
            reply(n, json!({ "at": now() as u64, "by": "person", "text": text }));
            n.insert("status".into(), "open".into());
        });
    }

    pub fn remove(&mut self, id: u64) {
        if self.get(id).is_some() {
            self.drop_one(id);
            self.save();
        }
    }

    pub fn clear_if(&mut self, test: impl Fn(&Value) -> bool) {
        let old: Vec<u64> = self.list.iter().filter(|n| test(n)).map(id_of).collect();
        for &id in &old {
            self.drop_one(id);
        }
        if !old.is_empty() {
            self.save();
        }
    }

    // ---- for AI tools ----
    pub fn report(&mut self, id: u64, who: &str, status: &str, text: &str) {
        self.change(id, false, |n| {
            n.insert("status".into(), status.into());
            if !text.is_empty() {
                reply(n, json!({ "at": now() as u64, "by": "tool", "who": who, "text": text }));
            }
        });
    }
}

fn reply(n: &mut Map<String, Value>, r: Value) {
    let Some(all) = n.entry("replies").or_insert_with(|| json!([])).as_array_mut() else { return };
    all.push(r);
    if all.len() > REPLIES {
        // A tool cannot push your own answers out.
        let old = all.iter().position(|r| r["by"] != "person").unwrap_or(0);
        all.remove(old);
    }
}

fn keep(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let _ = fs::remove_file(path);
    io::Write::write_all(&mut private::create(path)?, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(words: &str) -> Map<String, Value> {
        json!({ "author": "person", "comment": words }).as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn keeps_them_private_and_drops_the_right_ones() {
        let folder = std::env::temp_dir().join(format!("notes-{}", crate::private::word()));
        let mut n = Notes::open(&folder);
        let first = n.add(note("bigger"), Some(b"jpeg"));
        n.report(first, "Test", "question", "which one?");
        assert_eq!((n.get(first).unwrap()["status"].as_str(), n.said), (Some("question"), 1));
        n.answer(first, "the left one");
        for i in 0..60 {
            n.report(first, "Test", "working", &format!("{i}"));
        }
        let replies = n.get(first).unwrap()["replies"].as_array().unwrap().clone();
        assert!(replies.len() == REPLIES && replies.iter().any(|r| r["text"] == "the left one"), "your own answer stays");
        n.mark(first, true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &str| fs::metadata(folder.join("comments").join(p)).unwrap().permissions().mode() & 0o777;
            assert_eq!((mode(""), mode("comments.json"), mode("1.jpg")), (0o700, 0o600, 0o600));
        }

        let mut again = Notes::open(&folder);
        assert_eq!((again.list.clone(), again.next, again.waiting()), (n.list.clone(), 2, 0));
        for i in 0..MOST {
            again.add(note(&i.to_string()), None);
        }
        assert!(again.list.len() == MOST && again.get(first).is_none() && again.picture(first).is_none(), "the finished one goes first");
        assert!(again.get(2).is_some());

        let old = json!({ "next": 9, "list": [{ "id": 3, "at": 1, "status": "done" }, { "id": 4, "at": 1, "status": "open" }] });
        fs::write(folder.join("comments/comments.json"), old.to_string()).unwrap();
        let kept = Notes::open(&folder);
        assert_eq!((kept.list.len(), kept.next), (1, 9), "done long ago");
        let _ = fs::remove_dir_all(folder);
    }
}
