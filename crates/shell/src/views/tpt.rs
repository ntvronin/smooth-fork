//! My TPT: the user's day, and the card of something new. In Vietnamese only, like the app it belongs to.
use crate::state::*;
use crate::tpt::{Card, Do, Step};
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_compose::{Align, TextStyle};
use smooth_core::color::Color;
use smooth_core::date::minutes;
use smooth_core::mytpt::Pending;
use smooth_core::{rect, Rect};

pub const NAME: &str = "My TPT";
const W: f32 = 400.0;
const PAD: f32 = 16.0;
const HEAD: f32 = 40.0;

/// How the connection is.
pub fn status(st: &State) -> String {
    let t = &st.tpt;
    if st.cfg.mytpt.sample {
        return "Đang dùng dữ liệu mẫu".into();
    }
    match (&t.trouble, t.at) {
        (Some(e), _) => e.clone(),
        (None, Some(at)) => format!("Kết nối tốt, cập nhật lúc {}", st.clock(minutes(at))),
        _ if st.cfg.mytpt.address.is_empty() => "Chưa có địa chỉ cổng".into(),
        _ if t.key.is_none() => "Chưa có mã kết nối".into(),
        _ => "Đang chờ máy chủ trả lời".into(),
    }
}
/// The island in words.
pub fn summary(st: &State) -> String {
    match &st.tpt.today {
        Some(d) => format!("{}/{} việc đã xong, {} mục đang chờ", d.count().0, d.count().1, d.pending.len()),
        None => status(st),
    }
}

/// Goes down line by line. Without a painter it only measures.
struct Pen<'u, 'a, 'p> {
    ui: Option<&'u mut Ui<'a, 'p>>,
    a: Rect,
    y: f32,
}
impl<'a, 'p> Pen<'_, 'a, 'p> {
    fn row(&mut self, h: f32, f: impl FnOnce(&mut Ui<'a, 'p>, Rect)) {
        let r = rect(self.a.x, self.y, self.a.w, h);
        if let Some(ui) = &mut self.ui {
            f(ui, r);
        }
        self.y += h;
    }
    /// Text in as many lines as it needs, but not more than fit in `max`.
    fn words(&mut self, sh: &Shared, (x, w): (f32, f32), s: &str, (size, weight): (f32, u16), max: f32, color: impl Fn(&Ui) -> Color) {
        let h = sh.measure(s, size, weight, Some(w)).1.ceil().min(max);
        self.row(h, |ui, r| {
            let color = color(ui);
            ui.p.text(s, rect(r.x + x, r.y, w, h + 1.0), TextStyle { size, weight, align: Align::Left, color, wrap: true });
        });
    }
    fn gap(&mut self, h: f32) {
        self.y += h;
    }
}

fn glyph(kind: &str) -> char {
    match kind {
        "leave" | "leave_approve" | "leave_redo" => g::CALENDAR,
        "vehicle" | "test_drive" => g::KEY,
        "signing" => g::EDIT,
        _ => g::TODO,
    }
}

// The card.

pub fn card_size(st: &State, sh: &Shared) -> (f32, f32) {
    (W, lay_card(None, st, sh, rect(0.0, 0.0, W, 0.0)))
}
pub fn card(ui: &mut Ui) {
    let (st, sh, a) = (ui.st, ui.p.shared(), ui.p.area());
    lay_card(Some(ui), st, sh, a);
}
fn lay_card(ui: Option<&mut Ui>, st: &State, sh: &Shared, a: Rect) -> f32 {
    let t = &st.tpt;
    let mut p = Pen { ui, a: a.inset(PAD, 0.0), y: a.y + PAD };
    let w = p.a.w;
    if let Step::Done(s) = &t.step {
        p.row(28.0, |ui, r| {
            let label = ui.p.measure(s, 14.0, 600);
            let mut r = r.center((label + 26.0).min(r.w), r.h);
            let c = ui.c;
            ui.p.icon(g::CHECK, r.cut_left(18.0), 15.0, c.good);
            r.cut_left(8.0);
            ui.text(s, r, 14.0, 600, c.text);
        });
        return p.y - a.y + PAD;
    }
    let Some(card) = &t.card else { return PAD * 2.0 + 28.0 };
    let (icon, title, sub, link) = match card {
        Card::Pending(x) => (glyph(&x.kind), x.title.as_str(), x.sub.clone(), x.link.as_str()),
        Card::Notice(n) => (g::BELL, n.title.as_str(), n.body.clone(), n.link.as_str()),
        Card::Soon(e) => {
            let at = e.span().map_or(String::new(), |s| st.clock(minutes(s.0 + t.zone)));
            (g::CLOCK, e.title.as_str(), if e.location.is_empty() { format!("Bắt đầu lúc {at}") } else { format!("Bắt đầu lúc {at}, {}", e.location) }, e.link.as_str())
        }
    };
    let top = p.y;
    // The icon, the words next to it, and in the corner what else there is.
    p.row(0.0, |ui, r| {
        let c = ui.c;
        let i = rect(r.x, r.y + 1.0, 34.0, 34.0);
        ui.p.fill(i, 11.0, c.accent.alpha(0.18));
        ui.p.icon(icon, i, 16.0, c.accent);
        ui.icon_button(rect(r.right() - 24.0, r.y - 4.0, 28.0, 28.0), g::CLOSE, "Đóng", Act::Tpt(Do::Close));
        if !t.queue.is_empty() {
            ui.right(&format!("còn {}", t.queue.len()), rect(r.right() - 90.0, r.y, 60.0, 20.0), 11.5, 400, c.dim);
        }
    });
    let side = if t.queue.is_empty() { 34.0 } else { 76.0 };
    p.words(sh, (46.0, w - 46.0 - side), title, (14.0, 600), 58.0, |ui| ui.c.text);
    if !sub.is_empty() {
        p.gap(2.0);
        p.words(sh, (46.0, w - 46.0), &sub, (12.5, 400), 86.0, |ui| ui.c.dim);
    }
    p.y = p.y.max(top + 36.0);
    let decides = matches!(card, Card::Pending(x) if x.can_decide);
    if matches!(card, Card::Pending(x) if x.can_decide && x.needs_vehicle) && t.step == Step::Ask {
        cars(&mut p, st);
    }
    if let Some(e) = &t.error {
        p.gap(8.0);
        p.words(sh, (0.0, w), e, (12.5, 400), 54.0, |ui| ui.c.bad);
    }
    p.gap(12.0);
    p.row(36.0, |ui, r| {
        let c = ui.c;
        match &t.step {
            Step::Wait | Step::Sending => {
                let mut r = r;
                let left = t.countdown();
                let verb = if t.sending.as_ref().is_none_or(|d| d.approve) { "Duyệt" } else { "Từ chối" };
                if left.is_some() {
                    ui.button(r.cut_right(110.0), None, "Hoàn tác", Kind::Primary, Act::Tpt(Do::Undo));
                }
                ui.text(&left.map_or("Đang gửi…".to_string(), |n| format!("{verb}, gửi sau {n} giây")), r, 13.5, 600, c.text);
            }
            Step::Reason => {
                let mut r = r;
                ui.button(r.cut_right(76.0), None, "Gửi", Kind::Primary, Act::Submit(Field::TptReason));
                r.cut_right(8.0);
                ui.field(r, Field::TptReason, "Lý do từ chối", None, 13.0);
            }
            _ if decides => {
                let v = r.columns(3, 8.0);
                ui.button(v[0], Some(g::CHECK), "Duyệt", Kind::Primary, Act::Tpt(Do::Approve));
                ui.button(v[1], None, "Từ chối", Kind::Normal, Act::Tpt(Do::TurnDown));
                ui.button(v[2], None, "Để sau", Kind::Quiet, Act::Tpt(Do::Later));
            }
            _ => {
                let v = r.columns(2, 8.0);
                ui.button(v[0], None, "Mở My TPT", Kind::Primary, Act::Tpt(Do::Open(link.into())));
                ui.button(v[1], None, "Để sau", Kind::Quiet, Act::Tpt(Do::Later));
            }
        }
    });
    p.y - a.y + PAD
}
/// The vehicles to choose from, two next to each other.
fn cars(p: &mut Pen, st: &State) {
    const MOST: usize = 10;
    let t = &st.tpt;
    p.gap(10.0);
    let Some(all) = &t.vehicles else {
        return p.row(20.0, |ui, r| ui.text("Đang tải danh sách xe…", r, 12.5, 400, ui.c.dim));
    };
    if all.is_empty() {
        return p.row(20.0, |ui, r| ui.text("Không có xe nào để chọn", r, 12.5, 400, ui.c.dim));
    }
    for two in all[..all.len().min(MOST)].chunks(2) {
        p.row(40.0, |ui, r| {
            let c = ui.c;
            for (v, r) in two.iter().zip(r.columns(2, 8.0)) {
                let r = rect(r.x, r.y, r.w, 36.0);
                let on = t.vehicle.as_ref() == Some(&v.id);
                ui.p.fill(r, 11.0, if on { c.accent } else { c.track });
                let (main, more) = if on { (c.on_accent, c.on_accent) } else { (c.text, if v.busy || !v.note.is_empty() { c.warn } else { c.dim }) };
                let note = match (v.note.as_str(), v.busy) {
                    ("", true) => "Trùng giờ",
                    ("", false) => "Rảnh",
                    (n, _) => n,
                };
                let mut q = r.inset(12.0, 0.0);
                let w = (ui.p.measure(note, 11.5, 400) + 2.0).min(q.w * 0.5);
                ui.right(note, q.cut_right(w), 11.5, 400, more);
                q.cut_right(6.0);
                ui.text(&v.name, q, 13.0, 600, main);
                let s = ui.spot(r, &v.name, 11.0, Act::Tpt(Do::Vehicle(v.id.clone())));
                (s.role, s.detail) = (Role::Radio(on), note.into());
            }
        });
    }
    if all.len() > MOST {
        p.row(18.0, |ui, r| ui.text(&format!("Còn {} xe nữa, xem trên My TPT", all.len() - MOST), r, 12.0, 400, ui.c.dim));
    }
}

// The day.

pub fn size(st: &State, sh: &Shared, ctx: Ctx) -> (f32, f32) {
    let h = lay_day(None, st, sh, rect(0.0, 0.0, W - PAD * 2.0, 0.0));
    (W, (h + HEAD + PAD * 2.0).min(ctx.h - 90.0).min(680.0))
}
pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut h = rect(a.x, a.y, a.w, 28.0);
    a.cut_top(HEAD);
    let hide = st.cfg.mytpt.hide;
    ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::LINK, "Mở My TPT", Act::Tpt(Do::Open("/".into()))).tip = Some("Mở My TPT".into());
    ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::REFRESH, "Cập nhật", Act::Tpt(Do::Refresh)).tip = Some("Cập nhật".into());
    let q = h.cut_right(30.0).center(28.0, 28.0);
    let label = if hide { "Đang ẩn nội dung, bấm để hiện lại" } else { "Ẩn nội dung và không bật thẻ" };
    let s = ui.icon_button(q, g::HIDE, label, Act::Tpt(Do::Hide));
    (s.role, s.tip) = (Role::Toggle(hide), Some(label.into()));
    if hide {
        ui.p.fill(q, 14.0, c.accent.alpha(0.2));
        ui.p.icon(g::HIDE, q, 15.0, c.accent);
    }
    if st.cfg.mytpt.sample {
        ui.right("Dữ liệu mẫu", h.cut_right(84.0), 12.0, 600, c.warn);
    }
    ui.text("Hôm nay của tôi", h, 15.0, 600, c.text);
    let sh = ui.p.shared();
    let tall = lay_day(None, st, sh, rect(0.0, 0.0, a.w, 0.0));
    ui.out.body = Some((a, tall));
}
pub fn body(ui: &mut Ui) {
    let (st, sh, a) = (ui.st, ui.p.shared(), ui.p.area());
    lay_day(Some(ui), st, sh, a);
}

fn section(p: &mut Pen, name: &str, more: &str) {
    p.row(26.0, |ui, r| {
        ui.right(more, r, 12.0, 400, ui.c.dim);
        ui.text(name, r, 12.5, 600, ui.c.dim);
    });
}
fn lay_day(ui: Option<&mut Ui>, st: &State, sh: &Shared, a: Rect) -> f32 {
    let t = &st.tpt;
    let mut p = Pen { ui, a, y: a.y };
    if let Some(e) = &t.trouble {
        p.words(sh, (0.0, a.w), e, (12.5, 400), 54.0, |ui| ui.c.bad);
        p.gap(8.0);
    }
    let Some(day) = &t.today else {
        p.row(110.0, |ui, r| ui.empty(r, g::TODO, NAME, &status(ui.st)));
        p.row(36.0, |ui, r| {
            ui.button(r.center(150.0, 34.0), None, "Mở cài đặt", Kind::Normal, Act::Open(What::Settings(Page::Tpt)));
        });
        return p.y - a.y;
    };
    if !day.pending.is_empty() {
        section(&mut p, "Đang chờ anh", &day.pending.len().to_string());
        for x in &day.pending {
            waiting(&mut p, x);
        }
        p.gap(8.0);
    }
    let now = st.now - t.zone;
    section(&mut p, "Lịch", "");
    if day.events.is_empty() {
        p.row(28.0, |ui, r| ui.text("Hôm nay không có lịch", r, 13.0, 400, ui.c.faint));
    }
    let first_ahead = day.events.iter().position(|e| e.span().is_some_and(|s| s.0 > now));
    let line = |p: &mut Pen| {
        p.row(18.0, |ui, r| {
            let c = ui.c;
            ui.right("Bây giờ", rect(r.x, r.y, 46.0, r.h), 11.0, 600, c.accent);
            ui.p.circle(r.x + 58.0, r.cy(), 3.5, c.accent);
            ui.p.fill(rect(r.x + 58.0, r.cy() - 0.75, r.w - 58.0, 1.5), 0.75, c.accent);
        });
    };
    for (i, e) in day.events.iter().enumerate() {
        if first_ahead == Some(i) {
            line(&mut p);
        }
        let past = e.span().is_some_and(|s| s.1 < now);
        p.row(if e.location.is_empty() { 32.0 } else { 44.0 }, |ui, r| {
            let c = ui.c;
            let at = e.span().map_or("Cả ngày".into(), |s| ui.st.clock(minutes(s.0 + t.zone)));
            ui.right(&at, rect(r.x, r.y + 6.0, 46.0, 20.0), if e.span().is_some() { 13.0 } else { 11.0 }, 600, if past { c.faint } else { c.text });
            ui.p.fill(rect(r.x + 57.25, r.y, 1.5, r.h), 0.0, c.line);
            ui.p.circle(r.x + 58.0, r.y + 16.0, 3.5, if past { c.faint } else { c.text });
            let q = rect(r.x + 72.0, r.y + 6.0, r.w - 76.0, 20.0);
            ui.text(&e.title, q, 13.0, 400, if past { c.dim } else { c.text });
            if !e.location.is_empty() {
                ui.text(&e.location, q.offset(0.0, 18.0), 11.5, 400, c.faint);
            }
            ui.spot(rect(r.x, r.y + 1.0, r.w, r.h - 2.0), &e.title, 10.0, Act::Tpt(Do::Open(e.link.clone()))).detail = format!("{at} {}", e.location);
        });
    }
    if first_ahead.is_none() && !day.events.is_empty() {
        line(&mut p);
    }
    p.gap(8.0);
    let (done, all) = day.count();
    section(&mut p, "Việc hôm nay", &format!("Xong {done}/{all}"));
    if all == 0 {
        p.row(28.0, |ui, r| ui.text("Không có việc nào đến hạn", r, 13.0, 400, ui.c.faint));
    }
    for x in &day.tasks {
        p.row(36.0, |ui, r| {
            let c = ui.c;
            let mut q = r;
            let b = q.cut_left(30.0).center(20.0, 20.0);
            if x.closed() {
                ui.p.fill(b, 10.0, if x.done() { c.accent } else { c.track });
                ui.p.icon(if x.done() { g::CHECK } else { g::CLOSE }, b, 11.0, if x.done() { c.on_accent } else { c.dim });
            } else {
                ui.p.stroke(b, 10.0, 1.6, if x.late() { c.bad } else { c.dim });
            }
            if x.late() {
                let s = format!("Quá hạn {} ngày", x.days_overdue);
                let w = ui.p.measure(&s, 11.5, 400) + 4.0;
                ui.right(&s, q.cut_right(w), 11.5, 400, c.bad);
                q.cut_right(6.0);
            }
            ui.text(&x.title, q, 13.0, 400, if x.closed() { c.faint } else { c.text });
            ui.spot(rect(r.x + 30.0, r.y + 1.0, r.w - 30.0, r.h - 2.0), &x.title, 10.0, Act::Tpt(Do::Open(x.link.clone())));
            if x.can_tick && x.status != "skipped" {
                ui.spot(rect(r.x, r.y + 3.0, 30.0, 30.0), &x.title, 15.0, Act::Tpt(Do::Tick(x.id.clone(), x.source.clone(), !x.done()))).role = Role::Toggle(x.done());
            }
        });
    }
    p.y - a.y
}
fn waiting(p: &mut Pen, x: &Pending) {
    p.row(46.0, |ui, r| {
        let c = ui.c;
        let r = rect(r.x, r.y, r.w, 42.0);
        ui.card(r);
        let mut q = r.inset(12.0, 0.0);
        ui.p.icon(glyph(&x.kind), q.cut_left(18.0), 14.0, c.accent);
        q.cut_left(10.0);
        let tag = if x.can_decide { "Duyệt" } else { "Mở app" };
        let w = ui.p.measure(tag, 12.0, 600) + 2.0;
        ui.right(tag, q.cut_right(w), 12.0, 600, if x.can_decide { c.accent } else { c.dim });
        q.cut_right(8.0);
        ui.text(&x.title, q, 13.0, 400, c.text);
        let act = if x.can_decide { Do::Show(x.kind.clone(), x.id.clone()) } else { Do::Open(x.link.clone()) };
        ui.spot(r, &x.title, 14.0, Act::Tpt(act)).detail = format!("{tag}. {}", x.sub);
    });
}
