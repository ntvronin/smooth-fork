//! What browsers are fetching: they write to a file with a name of its own until it is whole.
use crate::Post;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Threading::{WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

#[derive(Clone, Debug, PartialEq)]
pub struct Fetching {
    /// `None` while the browser has not decided on one.
    pub name: Option<String>,
    pub path: String,
    pub bytes: u64,
    /// Bytes per second.
    pub speed: u64,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Now(Vec<Fetching>),
    /// The name and the path of a file that is whole.
    Done(String, String),
}

/// One that no longer grows has been given up, or paused.
const STALLED: Duration = Duration::from_secs(15);

fn partial(name: &str) -> Option<&str> {
    let (stem, end) = name.rsplit_once('.')?;
    (!stem.is_empty() && ["crdownload", "part"].iter().any(|e| end.eq_ignore_ascii_case(e))).then_some(stem)
}

struct Half {
    bytes: u64,
    speed: u64,
    looked: Instant,
    grew: Instant,
}
#[derive(Default)]
struct Watch {
    halves: HashMap<String, Half>,
    /// Whole files and their sizes.
    whole: HashMap<String, u64>,
    begun: bool,
}
impl Watch {
    /// Compare with what was there last time. Returns the names of the files that have been completed.
    fn look(&mut self, files: Vec<(String, u64)>, now: Instant) -> Vec<String> {
        let (halves, whole): (Vec<_>, Vec<_>) = files.into_iter().partition(|f| partial(&f.0).is_some());
        let mut gone: Vec<(String, Half)> = vec![];
        for name in self.halves.keys().filter(|n| !halves.iter().any(|h| h.0 == **n)).cloned().collect::<Vec<_>>() {
            gone.extend(self.halves.remove(&name).map(|h| (name, h)));
        }
        for (name, bytes) in halves {
            // It may only have been given its real name.
            let old = match self.halves.remove(&name) {
                Some(h) => Some(h),
                None => gone.iter().position(|g| g.1.bytes <= bytes && g.1.bytes > 0).map(|i| gone.swap_remove(i).1),
            };
            let half = match old {
                Some(h) => {
                    let time = now.duration_since(h.looked).as_secs_f64();
                    // Looks can come in quick succession, which says little about the speed.
                    if time < 0.5 {
                        Half { grew: if bytes > h.bytes { now } else { h.grew }, ..h }
                    } else {
                        Half { bytes, speed: (bytes.saturating_sub(h.bytes) as f64 / time) as u64, looked: now, grew: if bytes > h.bytes { now } else { h.grew } }
                    }
                }
                None => Half { bytes, speed: 0, looked: now, grew: now },
            };
            self.halves.insert(name, half);
        }
        let mut fresh: Vec<&(String, u64)> = whole.iter().filter(|(n, b)| *b > 0 && self.whole.get(n) != Some(b)).collect();
        let mut done = vec![];
        if self.begun {
            for (name, half) in gone {
                let stem = partial(&name).unwrap_or_default();
                // Without a file of that name or size it was cancelled.
                let at = fresh.iter().position(|f| f.0 == stem).or_else(|| fresh.iter().position(|f| f.1 >= half.bytes));
                done.extend(at.map(|i| fresh.swap_remove(i).0.clone()));
            }
        }
        self.whole = whole.into_iter().collect();
        self.begun = true;
        done
    }
    fn now(&self, dir: &Path, now: Instant) -> Vec<Fetching> {
        let mut v: Vec<_> = self
            .halves
            .iter()
            .filter(|(_, h)| now.duration_since(h.grew) < STALLED)
            .map(|(n, h)| Fetching {
                // Chromium: "Unconfirmed 123456.crdownload", in any language.
                name: partial(n).filter(|s| Path::new(s).extension().is_some()).map(Into::into),
                path: dir.join(n).to_string_lossy().into_owned(),
                bytes: h.bytes,
                speed: h.speed,
            })
            .collect();
        v.sort_by(|a, b| a.path.cmp(&b.path));
        v
    }
}

fn folder() -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        s.map(PathBuf::from)
    }
}
fn list(dir: &Path) -> Vec<(String, u64)> {
    let Ok(all) = std::fs::read_dir(dir) else { return vec![] };
    all.flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            // The folder itself learns the size of a file only when that is closed.
            let m = if partial(&name).is_some() { std::fs::metadata(e.path()) } else { e.metadata() }.ok()?;
            m.is_file().then_some((name, m.len()))
        })
        .collect()
}

pub fn start(post: Post<Event>) {
    crate::util::thread("downloads", move || {
        let Some(dir) = folder() else { return };
        let Ok(change) = (unsafe { FindFirstChangeNotificationW(&HSTRING::from(dir.as_path()), false, FILE_NOTIFY_CHANGE_FILE_NAME) }) else { return };
        let (mut watch, mut last) = (Watch::default(), vec![]);
        loop {
            for name in watch.look(list(&dir), Instant::now()) {
                let path = dir.join(&name).to_string_lossy().into_owned();
                post(Event::Done(name, path));
            }
            let now = watch.now(&dir, Instant::now());
            if now != last {
                last = now.clone();
                post(Event::Now(now));
            }
            // Asleep unless something is on its way.
            let wait = if last.is_empty() { INFINITE } else { 1000 };
            unsafe {
                if WaitForSingleObject(change, wait) == WAIT_OBJECT_0 && FindNextChangeNotification(change).is_err() {
                    return;
                }
            }
            // Changes come in bursts.
            std::thread::sleep(Duration::from_millis(60));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(v: &[(&str, u64)]) -> Vec<(String, u64)> {
        v.iter().map(|f| (f.0.to_string(), f.1)).collect()
    }

    #[test]
    fn a_download_is_followed_to_its_end() {
        let (mut w, t) = (Watch::default(), Instant::now());
        let at = |s: u64| t + Duration::from_secs(s);
        assert!(w.look(files(&[("old.pdf", 5)]), at(0)).is_empty(), "what was there is not news");
        assert!(w.look(files(&[("old.pdf", 5), ("Unconfirmed 1.crdownload", 100)]), at(1)).is_empty());
        assert_eq!(w.now(Path::new("d"), at(1))[0].name, None);
        assert!(w.look(files(&[("old.pdf", 5), ("a.zip.crdownload", 2100)]), at(2)).is_empty());
        let now = w.now(Path::new("d"), at(2));
        assert_eq!((now.len(), now[0].name.as_deref(), now[0].bytes, now[0].speed), (1, Some("a.zip"), 2100, 2000));
        assert_eq!(w.look(files(&[("old.pdf", 5), ("a.zip", 3000)]), at(3)), ["a.zip"]);
        assert!(w.now(Path::new("d"), at(3)).is_empty());
    }
    #[test]
    fn firefox_keeps_the_place_with_an_empty_file() {
        let (mut w, t) = (Watch::default(), Instant::now());
        w.look(files(&[]), t);
        assert!(w.look(files(&[("a.zip", 0), ("a.zip.part", 10)]), t).is_empty());
        assert_eq!(w.look(files(&[("a.zip", 90)]), t), ["a.zip"]);
    }
    #[test]
    fn cancelled_and_stalled_ones_go_quietly() {
        let (mut w, t) = (Watch::default(), Instant::now());
        w.look(files(&[("a.zip.crdownload", 10)]), t);
        assert!(w.now(Path::new("d"), t + STALLED).is_empty());
        assert!(w.look(files(&[]), t).is_empty());
        assert!(w.look(files(&[("saved by hand.txt", 10)]), t).is_empty());
    }
}
