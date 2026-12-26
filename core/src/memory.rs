// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
//! Last position per document and window options; atomic write, lock across windows

use crate::most::{Options, Record};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

pub const MAX_DOCUMENTS: usize = 200;
const FILE: &str = "pdf.json";

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct SavedData {
    version: u32,
    options: Option<Options>,
    docs: Vec<Record>,
}

fn load(folder: &Path) -> SavedData {
    fs::read(folder.join(FILE)).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default()
}

fn alter(folder: &Path, change: impl FnOnce(&mut SavedData)) -> io::Result<()> {
    fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    let open_up = |name: &str| OpenOptions::new().write(true).create(true).truncate(false).mode(0o600).open(folder.join(name));
    let lockscreen = open_up("pdf.lockscreen")?;
    lockscreen.lock()?;
    let mut u = load(folder);
    change(&mut u);
    u.version = 1;
    u.docs.truncate(MAX_DOCUMENTS);
    let mut f = open_up("pdf.json.fresh")?;
    f.set_len(0)?;
    f.write_all(&serde_json::to_vec_pretty(&u)?)?;
    f.sync_all()?;
    drop(f);
    fs::rename(folder.join("pdf.json.fresh"), folder.join(FILE))?;
    // The rename should survive power loss too
    File::open(folder)?.sync_all()
}

pub fn options(folder: &str) -> Options {
    load(Path::new(folder)).options.unwrap_or(Options { breadth: 0, tallness: 0, sidebar: true, contents: false, dark_ones: false })
}
pub fn save_options(folder: &str, options: Options) -> bool {
    alter(Path::new(folder), |u| u.options = Some(options)).is_ok()
}
pub fn doc(folder: &str, path: &str) -> Record {
    load(Path::new(folder)).docs.into_iter().find(|d| d.path == path).unwrap_or_default()
}
pub fn save_document(folder: &str, record: Record) -> bool {
    alter(Path::new(folder), |u| {
        u.docs.retain(|d| d.path != record.path);
        u.docs.insert(0, record)
    })
    .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(String);
    impl Folder {
        fn fresh_one(name: &str) -> Self {
            let p = std::env::temp_dir().join(format!("leven-pdf-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            Folder(p.to_str().unwrap().into())
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn z(path: &str, side: u32) -> Record {
        Record { path: path.into(), side, ratio: 0.25, mode: 1, zoom_level: 1.5, turn_angle: 0 }
    }

    #[test]
    fn remembers_and_overwrites() {
        let s = Folder::fresh_one("memory");
        assert!(doc(&s.0, "/a.pdf").path.is_empty());
        assert!(save_document(&s.0, z("/a.pdf", 3)) && save_document(&s.0, z("/b ěšč.pdf", 7)) && save_document(&s.0, z("/a.pdf", 9)));
        assert_eq!((doc(&s.0, "/a.pdf").side, doc(&s.0, "/b ěšč.pdf").side), (9, 7));
        assert!(save_options(&s.0, Options { breadth: 900, tallness: 700, sidebar: false, contents: true, dark_ones: true }));
        let v = options(&s.0);
        assert!(v.breadth == 900 && !v.sidebar && v.contents && v.dark_ones);
        assert_eq!(doc(&s.0, "/a.pdf").side, 9);
        assert!(!Path::new(&s.0).join("pdf.json.fresh").exists());
    }

    #[test]
    fn count_is_limited_keeping_newest() {
        let s = Folder::fresh_one("pocet");
        for i in 0..MAX_DOCUMENTS as u32 + 5 {
            save_document(&s.0, z(&format!("/{i}.pdf"), i));
        }
        assert_eq!(load(Path::new(&s.0)).docs.len(), MAX_DOCUMENTS);
        assert!(doc(&s.0, "/0.pdf").path.is_empty() && doc(&s.0, "/204.pdf").side == 204);
    }

    #[test]
    fn damaged_file_is_ok() {
        let s = Folder::fresh_one("vadny");
        fs::create_dir_all(&s.0).unwrap();
        fs::write(Path::new(&s.0).join(FILE), b"{\"version\":1,\"dokum").unwrap();
        assert!(options(&s.0).sidebar);
        assert!(save_document(&s.0, z("/a.pdf", 1)));
        assert_eq!(doc(&s.0, "/a.pdf").side, 1);
    }

    #[test]
    fn concurrent_write_loses_nothing() {
        let s = Folder::fresh_one("soubeh");
        std::thread::scope(|v| {
            for t in 0..4 {
                let s = &s.0;
                v.spawn(move || (0..10).for_each(|i| assert!(save_document(s, z(&format!("/{t}-{i}"), i)))));
            }
        });
        assert_eq!(load(Path::new(&s.0)).docs.len(), 40);
    }

    #[test]
    fn unwritable_folder_returns_false() {
        assert!(!save_document("/proc/neexistuje", z("/a", 1)));
    }
}
