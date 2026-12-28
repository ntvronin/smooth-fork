//! My TPT: asks its server what the user's day holds, opens a card when something new waits there,
//! and sends back what was decided. Nothing is sent before the time to take it back is over.
use crate::acts::At;
use crate::app::{file, App, Tick};
use crate::jobs::{Link, Msg};
use crate::overlay::Slot;
use crate::state::*;
use crate::views::topic;
use smooth_core::config::Island;
use smooth_core::edit::TextBox;
use smooth_core::mytpt::{self as day, Event, Notice, Pending, Today, Told, Vehicle};
use smooth_platform::{notify, secret, util, web};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// How often to ask, in milliseconds.
const ASK: u64 = 15_000;
/// How long a decision can be taken back.
const REGRET: Duration = Duration::from_secs(5);
/// An event is told this long before it starts, in seconds.
const AHEAD: i64 = 600;
/// What could not be shown for this long is only counted.
const STALE: Duration = Duration::from_secs(600);
/// A card that has just come up under the pointer does not take a click that was meant for something else.
const SETTLE: Duration = Duration::from_millis(500);

pub fn key_file() -> PathBuf {
    file("mytpt.key")
}

#[derive(Clone, Debug, PartialEq)]
pub enum Card {
    Pending(Pending),
    Notice(Notice),
    /// It starts soon.
    Soon(Event),
}

/// How far the card is.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Step {
    #[default]
    Ask,
    /// Why is it turned down?
    Reason,
    /// Decided, but not sent yet.
    Wait,
    Sending,
    Done(String),
}

#[derive(Clone, Debug)]
pub struct Decision {
    pub what: Pending,
    pub approve: bool,
    note: String,
    vehicle: Option<String>,
    request: String,
    at: Instant,
    gone: bool,
}

impl Decision {
    /// For pictures and tests.
    pub fn sample() -> Decision {
        Decision { what: day::sample_pending(0), approve: true, note: String::new(), vehicle: None, request: String::new(), at: Instant::now() + REGRET, gone: false }
    }
}

/// What can be done with all this.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Refresh,
    Hide,
    Forget,
    Sample,
    /// Id, source, and whether it is done.
    Tick(String, String, bool),
    /// Look at one of those that wait: type and id.
    Show(String, String),
    Open(String),
    Vehicle(String),
    Approve,
    TurnDown,
    Undo,
    Later,
    Close,
}

/// The status of the answer, 0 when there was none, and what to tell.
type Trouble = (u32, String);
pub struct Answer {
    turn: u32,
    what: What,
}
enum What {
    Today(Result<Today, Trouble>),
    Vehicles(String, Result<Vec<Vehicle>, Trouble>),
    Decided(Result<(), Trouble>),
    Ticked(Result<(), Trouble>),
}

#[derive(Default)]
pub struct Tpt {
    pub key: Option<String>,
    pub today: Option<Today>,
    pub trouble: Option<String>,
    /// The server does not know the key; asking again is of no use.
    refused: bool,
    /// Local time minus UTC.
    pub zone: i64,
    /// When it answered last, in local time.
    pub at: Option<i64>,
    /// Something came in that nobody has looked at.
    pub fresh: bool,
    pub queue: VecDeque<(Card, Instant)>,
    pub card: Option<Card>,
    pub step: Step,
    /// What is wrong with the card.
    pub error: Option<String>,
    pub vehicles: Option<Vec<Vehicle>>,
    pub vehicle: Option<String>,
    pub sending: Option<Decision>,
    until: Option<Instant>,
    born: Option<Instant>,
    told: Told,
    asking: bool,
    fails: u32,
    /// Answers to an earlier connection are not for this one.
    turn: u32,
    sampled: usize,
}
impl Tpt {
    /// Seconds until what was decided is sent.
    pub fn countdown(&self) -> Option<u64> {
        self.sending.as_ref().filter(|d| !d.gone).map(|d| d.at.saturating_duration_since(Instant::now()).as_secs_f32().ceil() as u64)
    }
    /// What the card shows, so that it cross-fades only to something else.
    pub fn face(&self) -> String {
        let card = match &self.card {
            Some(Card::Pending(p)) => p.key(),
            Some(Card::Notice(n)) => n.id.clone(),
            Some(Card::Soon(e)) => e.id.clone(),
            None => String::new(),
        };
        format!("card{card}{:?}", self.step)
    }
    fn put(&mut self, c: Card) {
        (self.card, self.step, self.error, self.vehicles, self.vehicle, self.until) = (Some(c), Step::Ask, None, None, None, None);
        self.born = Some(Instant::now());
    }
}

/// Ask the server something, away from the interface.
fn send(link: &Link, to: (String, String), turn: u32, body: String, tries: u32, wrap: impl FnOnce(Result<String, Trouble>) -> What + Send + 'static) {
    let link = link.clone();
    util::thread("my tpt", move || {
        let mut left = tries;
        let r = loop {
            left -= 1;
            match web::post(&to.0, &to.1, &body) {
                Ok((200..=299, text)) => break Ok(text),
                Ok((code, text)) => {
                    let known = match code {
                        401 | 403 => "Mã kết nối sai hoặc đã bị thu hồi".to_string(),
                        429 => "Máy chủ đang bận, sẽ thử lại sau".to_string(),
                        _ => format!("Máy chủ báo lỗi {code}"),
                    };
                    break Err((code, day::trouble(&text).unwrap_or(known)));
                }
                Err(_) if left > 0 => std::thread::sleep(Duration::from_millis(1500)),
                Err(_) => break Err((0, "Không kết nối được My TPT".to_string())),
            }
        };
        link.send(Msg::Tpt(Answer { turn, what: wrap(r) }));
    });
}

impl App {
    fn tpt_on(&self) -> bool {
        self.st.cfg.bar.order.contains(&Island::Tpt)
    }
    fn tpt_server(&self) -> Option<(String, String)> {
        let address = &self.st.cfg.mytpt.address;
        self.st.tpt.key.clone().filter(|_| address.starts_with("https://")).map(|k| (address.clone(), k))
    }

    pub fn tpt_ask(&mut self) {
        if !self.tpt_on() {
            return;
        }
        self.st.tpt.zone = util::local_now() - util::now();
        if self.st.cfg.mytpt.sample {
            if self.st.tpt.today.is_none() {
                let t = day::sample(util::now());
                self.tpt_news(t);
            }
            return;
        }
        if self.st.tpt.refused || self.st.tpt.asking {
            return;
        }
        let Some(to) = self.tpt_server() else { return };
        if !self.visible {
            return self.after(Tick::Tpt, 60_000);
        }
        self.st.tpt.asking = true;
        send(&self.link, to, self.st.tpt.turn, day::ask_today().to_string(), 1, |r| What::Today(r.and_then(|t| Today::parse(&t).map_err(|_| (0, "Máy chủ trả lời không đúng khuôn".into())))));
    }

    pub fn tpt_answer(&mut self, a: Answer) {
        if a.turn != self.st.tpt.turn {
            return;
        }
        self.dirty |= topic::TPT;
        match a.what {
            What::Today(r) => {
                self.st.tpt.asking = false;
                match r {
                    Ok(t) => {
                        (self.st.tpt.trouble, self.st.tpt.fails) = (None, 0);
                        self.later(Tick::Tpt, ASK);
                        self.tpt_news(t);
                    }
                    Err((code, text)) => {
                        let t = &mut self.st.tpt;
                        t.trouble = Some(text);
                        t.refused = matches!(code, 401 | 403);
                        t.fails = (t.fails + 1).min(5);
                        let wait = (ASK << t.fails).min(300_000);
                        if !t.refused {
                            self.later(Tick::Tpt, wait);
                        }
                    }
                }
            }
            What::Vehicles(id, r) => {
                let t = &mut self.st.tpt;
                if matches!(&t.card, Some(Card::Pending(p)) if p.id == id) {
                    match r {
                        Ok(v) => t.vehicles = Some(v),
                        Err((_, e)) => t.error = Some(e),
                    }
                }
            }
            What::Ticked(r) => {
                if let Err((_, e)) = r {
                    self.say(crate::views::tpt::NAME, &e);
                }
                self.later(Tick::Tpt, 300);
            }
            What::Decided(r) => {
                let Some(d) = self.st.tpt.sending.take() else { return };
                let open = self.tpt_open();
                let t = &mut self.st.tpt;
                match r {
                    Ok(()) => {
                        if let Some(day) = &mut t.today {
                            day.pending.retain(|p| !p.same(&d.what));
                        }
                        if open {
                            t.step = Step::Done(if d.approve { "Đã duyệt" } else { "Đã từ chối" }.into());
                            t.until = Some(Instant::now() + Duration::from_millis(1400));
                        }
                    }
                    Err((code, e)) => {
                        // Without an answer it may have arrived all the same.
                        let e = if code == 0 { "Mất kết nối, chưa rõ đã gửi được chưa. Anh kiểm tra trên My TPT.".to_string() } else { e };
                        if open {
                            (t.step, t.error) = (Step::Ask, Some(e));
                            t.until = self.soft.then(|| Instant::now() + Duration::from_secs(30));
                        } else {
                            self.say(crate::views::tpt::NAME, &e);
                        }
                    }
                }
                self.later(Tick::TptCard, 0);
                self.later(Tick::Tpt, 1000);
            }
        }
    }

    /// What the day holds now, and what of it is new.
    fn tpt_news(&mut self, mut now: Today) {
        let t = &mut self.st.tpt;
        if let Some(d) = t.sending.as_ref().filter(|d| d.gone) {
            now.pending.retain(|p| !p.same(&d.what));
        }
        let (pending, notices) = t.told.news(&now);
        t.fresh |= !(pending.is_empty() && notices.is_empty());
        let at = Instant::now();
        if let Some((start, e)) = now.soon(util::now(), AHEAD) {
            if t.told.once(format!("e:{}:{start}", e.id)) {
                t.queue.push_back((Card::Soon(e.clone()), at));
            }
        }
        t.queue.extend(pending.into_iter().map(Card::Pending).chain(notices.into_iter().map(Card::Notice)).map(|c| (c, at)));
        // Somebody may have dealt with it elsewhere meanwhile.
        t.queue.retain(|(c, _)| !matches!(c, Card::Pending(p) if !now.pending.contains(p)));
        if let (Some(Card::Pending(p)), Step::Ask | Step::Reason) = (&t.card, &t.step) {
            match now.pending.iter().find(|x| x.same(p)) {
                Some(new) if new != p => {
                    let new = Card::Pending(new.clone());
                    t.queue.retain(|(c, _)| *c != new);
                    let until = t.until;
                    t.put(new);
                    t.error = Some("Nội dung vừa thay đổi, anh xem lại".into());
                    t.until = until;
                }
                Some(_) => {}
                None => {
                    t.step = Step::Done("Đã được xử lý ở nơi khác".into());
                    t.until = Some(at + Duration::from_secs(3));
                }
            }
            self.after(Tick::TptCard, 0);
        }
        self.st.tpt.today = Some(now);
        self.st.tpt.at = Some(util::local_now());
        self.dirty |= topic::TPT;
        self.tpt_load_vehicles();
        self.tpt_show();
    }

    fn tpt_open(&self) -> bool {
        self.panel() == Some(&crate::state::What::Card)
    }
    /// Open the card of the next thing, if this is a moment for it.
    fn tpt_show(&mut self) {
        self.st.tpt.queue.retain(|(_, at)| at.elapsed() < STALE);
        if self.st.cfg.mytpt.hide {
            self.st.tpt.queue.clear();
        }
        let busy = self.shown.panel.is_some() || self.shown.menu.is_some() || self.st.tpt.sending.is_some();
        if self.st.tpt.queue.is_empty() || busy || !self.visible || self.game || self.quiet() || util::presenting() {
            return;
        }
        let m = self.here();
        if self.covered.contains(&m) {
            return;
        }
        let Some(from) = self.screen(m).and_then(|s| s.island(Island::Tpt).or_else(|| s.island(Island::Pill))) else { return };
        let Some((card, _)) = self.st.tpt.queue.pop_front() else { return };
        self.st.tpt.put(card);
        self.st.tpt.until = Some(Instant::now() + self.tpt_time());
        self.open_soft(crate::state::What::Card, m, from);
        self.dirty |= topic::TPT;
        self.tpt_load_vehicles();
        self.later(Tick::TptCard, 0);
    }
    fn tpt_time(&self) -> Duration {
        Duration::from_secs(self.st.cfg.mytpt.seconds as u64)
    }
    fn tpt_load_vehicles(&mut self) {
        let t = &self.st.tpt;
        let Some(Card::Pending(p)) = t.card.as_ref().filter(|_| t.vehicles.is_none() && t.step == Step::Ask) else { return };
        if !p.can_decide || !p.needs_vehicle {
            return;
        }
        if self.st.cfg.mytpt.sample {
            self.st.tpt.vehicles = Some(day::sample_vehicles());
        } else if let Some(to) = self.tpt_server() {
            let id = p.id.clone();
            send(&self.link, to, t.turn, day::ask_vehicles(&id).to_string(), 2, move |r| What::Vehicles(id, r.and_then(|v| day::vehicles(&v).map_err(|_| (0, "Không đọc được danh sách xe".into())))));
        }
    }

    /// The card's time: the countdown, and when it leaves.
    pub fn tpt_card(&mut self) {
        let now = Instant::now();
        self.dirty |= topic::TPT;
        if let Some(at) = self.st.tpt.sending.as_ref().filter(|d| !d.gone).map(|d| d.at) {
            if at <= now {
                self.tpt_send();
            } else {
                // Just after the number changes.
                let left = at - now;
                self.at(Tick::TptCard, now + Duration::from_millis((left.subsec_millis() as u64 + 5).min(left.as_millis() as u64 + 1)));
            }
        }
        let Some(until) = self.st.tpt.until.filter(|_| self.tpt_open()) else { return };
        let finished = matches!(self.st.tpt.step, Step::Done(_));
        if until > now {
            self.at(Tick::TptCard, until);
        } else if !finished && (!self.soft || matches!(self.hover, Some((_, Slot::Pop, _)))) {
            // Somebody is reading it.
            let more = now + Duration::from_secs(3);
            self.st.tpt.until = Some(more);
            self.at(Tick::TptCard, more);
        } else {
            self.tpt_next();
        }
    }
    fn tpt_next(&mut self) {
        if self.tpt_open() {
            self.close(!self.soft);
        }
        if self.st.tpt.sending.is_none() {
            (self.st.tpt.card, self.st.tpt.until, self.st.tpt.step) = (None, None, Step::Ask);
        }
        self.tpt_show();
    }

    fn tpt_decide(&mut self, approve: bool, note: String) {
        let t = &mut self.st.tpt;
        let Some(Card::Pending(p)) = t.card.clone().filter(|_| t.sending.is_none()) else { return };
        if !p.can_decide {
            return;
        }
        if approve && p.needs_vehicle && t.vehicle.is_none() {
            t.error = Some("Anh chọn xe trước".into());
            self.dirty |= topic::TPT;
            return;
        }
        let vehicle = t.vehicle.clone().filter(|_| approve);
        let request = format!("{:?}", windows::core::GUID::new().unwrap_or_default()).to_lowercase();
        t.sending = Some(Decision { what: p, approve, note, vehicle, request, at: Instant::now() + REGRET, gone: false });
        (t.step, t.error, t.until) = (Step::Wait, None, None);
        self.dirty |= topic::TPT;
        self.later(Tick::TptCard, 0);
    }
    fn tpt_send(&mut self) {
        let to = self.tpt_server();
        let sample = self.st.cfg.mytpt.sample;
        let t = &mut self.st.tpt;
        let Some(d) = t.sending.as_mut() else { return };
        d.gone = true;
        t.step = Step::Sending;
        let turn = t.turn;
        let body = day::decide(&d.what, d.approve, &d.note, d.vehicle.as_deref(), &d.request).to_string();
        match to {
            _ if sample => self.tpt_answer(Answer { turn, what: What::Decided(Ok(())) }),
            // The same request twice is only one decision.
            Some(to) => send(&self.link, to, turn, body, 2, |r| What::Decided(r.map(|_| ()))),
            None => self.tpt_answer(Answer { turn, what: What::Decided(Err((401, "Chưa có mã kết nối".into()))) }),
        }
    }
    /// The reason is written.
    pub fn tpt_turn_down(&mut self) {
        let note = self.st.draft(Field::TptReason).trim().to_string();
        if note.is_empty() {
            self.st.tpt.error = Some("Anh ghi lý do trước".into());
            self.dirty |= topic::TPT;
            return;
        }
        self.set_field(None);
        self.tpt_decide(false, note);
    }

    pub fn tpt(&mut self, d: Do, at: At) {
        self.dirty |= topic::TPT;
        let rushed = self.st.tpt.born.is_some_and(|b| b.elapsed() < SETTLE);
        match d {
            Do::Refresh => {
                (self.st.tpt.refused, self.st.tpt.fails) = (false, 0);
                self.later(Tick::Tpt, 0);
            }
            Do::Hide => self.set(|c| c.mytpt.hide ^= true),
            Do::Forget => {
                let _ = std::fs::remove_file(key_file());
                self.st.tpt.key = None;
                self.tpt_changed(true);
            }
            Do::Sample => {
                let t = &mut self.st.tpt;
                let p = day::sample_pending(t.sampled);
                t.sampled += 1;
                if let Some(day) = &mut t.today {
                    day.pending.retain(|x| !x.same(&p));
                    day.pending.push(p.clone());
                }
                t.fresh = true;
                t.queue.push_back((Card::Pending(p), Instant::now()));
                self.close(true);
                self.tpt_show();
            }
            Do::Tick(id, source, done) => {
                let Some(task) = self.st.tpt.today.as_mut().and_then(|t| t.tasks.iter_mut().find(|t| t.id == id && t.source == source)) else { return };
                let body = day::tick(task, done).to_string();
                task.status = if done { "done" } else { "open" }.into();
                if self.st.cfg.mytpt.sample {
                    return;
                }
                if let Some(to) = self.tpt_server() {
                    send(&self.link, to, self.st.tpt.turn, body, 2, |r| What::Ticked(r.map(|_| ())));
                }
            }
            Do::Show(kind, id) => {
                if self.st.tpt.sending.is_some() {
                    return;
                }
                let Some(p) = self.st.tpt.today.as_ref().and_then(|t| t.pending.iter().find(|p| p.kind == kind && p.id == id)).cloned() else { return };
                self.st.tpt.queue.retain(|(c, _)| !matches!(c, Card::Pending(x) if x.same(&p)));
                self.st.tpt.put(Card::Pending(p));
                self.open(crate::state::What::Card, Some(at.monitor), None);
                self.tpt_load_vehicles();
            }
            Do::Open(link) => match day::address(&self.st.cfg.mytpt.app, &link) {
                Some(u) => self.act(Act::Url(u), at),
                None => self.say(crate::views::tpt::NAME, "Chưa có địa chỉ ứng dụng trong Settings"),
            },
            Do::Vehicle(id) => (self.st.tpt.vehicle, self.st.tpt.error) = (Some(id), None),
            Do::Approve if rushed => {}
            Do::Approve => self.tpt_decide(true, String::new()),
            Do::TurnDown if rushed || self.st.tpt.sending.is_some() => {}
            Do::TurnDown => {
                (self.st.tpt.step, self.st.tpt.error, self.st.tpt.until) = (Step::Reason, None, None);
                if let Some(h) = self.screen(at.monitor).map(|s| s.input).filter(|_| self.soft) {
                    self.keep_open(h);
                }
                self.st.drafts.insert(Field::TptReason, TextBox::default());
                self.set_field(Some(Field::TptReason));
            }
            Do::Undo => {
                if self.st.tpt.sending.as_ref().is_some_and(|d| !d.gone) {
                    self.st.tpt.sending = None;
                    self.st.tpt.step = Step::Ask;
                    self.st.tpt.until = self.soft.then(|| Instant::now() + self.tpt_time());
                    self.later(Tick::TptCard, 0);
                }
            }
            Do::Later => self.tpt_next(),
            Do::Close => {
                self.st.tpt.queue.clear();
                self.tpt_next();
            }
        }
    }

    /// One of the fields in the settings has been left.
    pub fn tpt_setting(&mut self, f: Field, text: String) {
        if f == Field::TptKey {
            if text.len() >= 12 && secret::save(&key_file(), &text) {
                self.st.tpt.key = Some(text);
                self.st.drafts.remove(&f);
                self.tpt_changed(true);
            }
            return;
        }
        let t = text.trim_end_matches('/').to_string();
        if !t.is_empty() && !t.starts_with("https://") {
            return self.say(smooth_core::i18n::tr("Only addresses that start with https:// work"), "");
        }
        self.set(|c| *if f == Field::TptApp { &mut c.mytpt.app } else { &mut c.mytpt.address } = t);
    }
    /// `whole`: it is another server, or another user of it.
    pub fn tpt_changed(&mut self, whole: bool) {
        if whole {
            if self.tpt_open() {
                self.close(false);
            }
            let old = std::mem::take(&mut self.st.tpt);
            self.st.tpt = Tpt { key: old.key, turn: old.turn + 1, sampled: old.sampled, ..Default::default() };
        }
        self.dirty |= topic::ALL;
        self.later(Tick::Tpt, 0);
    }
    /// Whether this notification is one the bar tells about itself. It is a good moment to ask, too.
    pub fn tpt_tells(&mut self, n: &notify::Note) -> bool {
        let t = &self.st.tpt;
        let mine = self.tpt_on() && !self.st.cfg.mytpt.sample && t.today.is_some() && t.trouble.is_none() && day::from_app(&self.st.cfg.mytpt.app, &n.app, n.link.as_deref());
        if mine {
            self.later(Tick::Tpt, 0);
        }
        mine
    }
}
