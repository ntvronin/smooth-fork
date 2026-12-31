//! My TPT: what the bar shows of the user's day there, and what it sends back.
use crate::date::{Date, DAY};
use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};
use std::collections::HashSet;

/// `null` is as good as nothing at all.
fn nil<'d, D: Deserializer<'d>, T: Deserialize<'d> + Default>(d: D) -> Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Event {
    pub id: String,
    #[serde(deserialize_with = "nil")]
    pub source: String,
    #[serde(deserialize_with = "nil")]
    pub title: String,
    #[serde(deserialize_with = "nil")]
    pub start_at: String,
    #[serde(deserialize_with = "nil")]
    pub end_at: String,
    #[serde(deserialize_with = "nil")]
    pub all_day: bool,
    #[serde(deserialize_with = "nil")]
    pub location: String,
    #[serde(deserialize_with = "nil")]
    pub link: String,
}
impl Event {
    /// Start and end in UTC, for one that has a time.
    pub fn span(&self) -> Option<(i64, i64)> {
        let start = moment(&self.start_at).filter(|_| !self.all_day)?;
        Some((start, moment(&self.end_at).unwrap_or(start).max(start)))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Task {
    pub id: String,
    #[serde(deserialize_with = "nil")]
    pub source: String,
    #[serde(deserialize_with = "nil")]
    pub title: String,
    #[serde(deserialize_with = "nil")]
    pub due_date: String,
    #[serde(deserialize_with = "nil")]
    pub status: String,
    #[serde(deserialize_with = "nil")]
    pub days_overdue: i64,
    #[serde(deserialize_with = "nil")]
    pub can_tick: bool,
    #[serde(deserialize_with = "nil")]
    pub link: String,
}
impl Task {
    pub fn done(&self) -> bool {
        self.status == "done"
    }
    /// Done, or not needed any more.
    pub fn closed(&self) -> bool {
        matches!(self.status.as_str(), "done" | "skipped")
    }
    pub fn late(&self) -> bool {
        self.days_overdue > 0 && !self.closed()
    }
}

/// Something that waits for the user.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Pending {
    #[serde(rename = "type")]
    pub kind: String,
    pub id: String,
    #[serde(deserialize_with = "nil")]
    pub title: String,
    #[serde(deserialize_with = "nil")]
    pub sub: String,
    #[serde(deserialize_with = "nil")]
    pub link: String,
    #[serde(deserialize_with = "nil")]
    pub can_decide: bool,
    #[serde(deserialize_with = "nil")]
    pub needs_vehicle: bool,
    /// Sent back as it came.
    pub version: Value,
}
impl Pending {
    pub fn key(&self) -> String {
        format!("p:{}:{}:{}", self.kind, self.id, self.version)
    }
    pub fn same(&self, o: &Pending) -> bool {
        (&self.kind, &self.id) == (&o.kind, &o.id)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Notice {
    pub id: String,
    #[serde(deserialize_with = "nil")]
    pub title: String,
    #[serde(deserialize_with = "nil")]
    pub body: String,
    #[serde(deserialize_with = "nil")]
    pub link: String,
    #[serde(deserialize_with = "nil")]
    pub created_at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Vehicle {
    pub id: String,
    #[serde(deserialize_with = "nil")]
    pub name: String,
    /// Taken at that time.
    #[serde(deserialize_with = "nil")]
    pub busy: bool,
    #[serde(deserialize_with = "nil")]
    pub note: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Today {
    #[serde(deserialize_with = "nil")]
    pub events: Vec<Event>,
    #[serde(deserialize_with = "nil")]
    pub tasks: Vec<Task>,
    #[serde(deserialize_with = "nil")]
    pub pending: Vec<Pending>,
    #[serde(deserialize_with = "nil")]
    pub notices: Vec<Notice>,
}
impl Today {
    pub fn parse(s: &str) -> Result<Today, String> {
        serde_json::from_str(s).map_err(|e| e.to_string())
    }
    /// How many tasks are off the list, and how many there are.
    pub fn count(&self) -> (usize, usize) {
        (self.tasks.iter().filter(|t| t.closed()).count(), self.tasks.len())
    }
    pub fn late(&self) -> bool {
        self.tasks.iter().any(Task::late)
    }
    /// The next event that starts within `secs`.
    pub fn soon(&self, now: i64, secs: i64) -> Option<(i64, &Event)> {
        self.events.iter().filter_map(|e| Some((e.span()?.0, e))).filter(|(t, _)| (now..=now + secs).contains(t)).min_by_key(|x| x.0)
    }
}

/// The server names a vehicle by its plate, and says apart from `busy` that it is in the workshop.
pub fn vehicles(s: &str) -> Result<Vec<Vehicle>, String> {
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Car {
        #[serde(flatten)]
        car: Vehicle,
        #[serde(deserialize_with = "nil")]
        plate: String,
        #[serde(rename = "type", deserialize_with = "nil")]
        kind: String,
        #[serde(deserialize_with = "nil")]
        status: String,
    }
    #[derive(Deserialize)]
    struct Answer {
        vehicles: Vec<Car>,
    }
    let named = |c: Car| {
        let mut v = c.car;
        let names = [std::mem::take(&mut v.name), c.plate, c.kind];
        v.name = names.into_iter().find(|n| !n.trim().is_empty()).unwrap_or_else(|| "Xe chưa có biển số".into());
        if v.note.is_empty() && !v.busy && c.status == "dang_bao_duong" {
            v.note = "Bảo dưỡng".into();
        }
        v
    };
    serde_json::from_str::<Answer>(s).map(|a| a.vehicles.into_iter().map(named).collect()).map_err(|e| e.to_string())
}
/// What the server says went wrong.
pub fn trouble(s: &str) -> Option<String> {
    serde_json::from_str::<Value>(s).ok()?.get("error")?.as_str().filter(|t| !t.is_empty()).map(String::from)
}

pub fn ask_today() -> Value {
    json!({ "op": "today" })
}
pub fn ask_vehicles(id: &str) -> Value {
    json!({ "op": "vehicles", "id": id })
}
pub fn tick(t: &Task, done: bool) -> Value {
    json!({ "op": "tick", "id": t.id, "source": t.source, "done": done })
}
/// `request`: the same for every try, so that nothing is decided twice.
pub fn decide(p: &Pending, approve: bool, note: &str, vehicle: Option<&str>, request: &str) -> Value {
    json!({
        "op": "decide", "type": p.kind, "id": p.id, "version": p.version, "action": if approve { "approve" } else { "reject" },
        "note": note, "vehicle_id": vehicle, "request_id": request,
    })
}

/// Which news has been told already.
#[derive(Default)]
pub struct Told(Option<HashSet<String>>);
impl Told {
    /// What is new since the last time. The first time nothing is: it was there before the bar.
    pub fn news(&mut self, t: &Today) -> (Vec<Pending>, Vec<Notice>) {
        let first = self.0.is_none();
        let told = self.0.get_or_insert_default();
        let pending: Vec<_> = t.pending.iter().filter(|p| told.insert(p.key())).cloned().collect();
        let notices: Vec<_> = t.notices.iter().filter(|n| told.insert(format!("n:{}", n.id))).cloned().collect();
        if first {
            return Default::default();
        }
        (pending, notices)
    }
    /// `true` the first time only.
    pub fn once(&mut self, key: String) -> bool {
        self.0.get_or_insert_default().insert(key)
    }
}

/// `2026-12-28T07:15:00.123+07:00` in seconds since 1970, UTC.
pub fn moment(s: &str) -> Option<i64> {
    let day = Date::parse(s.get(..10)?)?;
    let rest = s.get(11..)?;
    let at = rest.find(['Z', 'z', '+', '-']);
    let (time, zone) = at.map_or((rest, ""), |i| rest.split_at(i));
    let mut p = time.split(':');
    let (h, m): (i64, i64) = (p.next()?.parse().ok()?, p.next()?.parse().ok()?);
    let sec: i64 = p.next().map_or(Some(0), |s| s.split('.').next()?.parse().ok())?;
    if !(0..24).contains(&h) || !(0..60).contains(&m) || !(0..61).contains(&sec) {
        return None;
    }
    let off = match zone.get(1..).filter(|z| !z.is_empty()) {
        None => 0,
        Some(z) => {
            let z = z.replace(':', "");
            let (h, m): (i64, i64) = (z.get(..2)?.parse().ok()?, z.get(2..4).map_or(Some(0), |m| m.parse().ok())?);
            (h * 60 + m) * 60 * if zone.starts_with('-') { -1 } else { 1 }
        }
    };
    Some(day.days() * DAY + h * 3600 + m * 60 + sec - off)
}

fn host(u: &str) -> Option<&str> {
    u.strip_prefix("https://")?.split(['/', '?', '#']).next().filter(|h| !h.is_empty() && !h.contains('@'))
}
/// Where a link of the app leads. Nothing outside of the app is ever opened.
pub fn address(app: &str, link: &str) -> Option<String> {
    let own = host(app)?;
    if link.starts_with('/') && !link.starts_with("//") && !link.contains('\\') {
        return Some(format!("https://{own}{link}"));
    }
    (host(link)? == own).then(|| link.to_string())
}
/// Is this notification of a browser or an installed web app one of My TPT's, which the bar tells itself?
pub fn from_app(app: &str, name: &str, link: Option<&str>) -> bool {
    let plain: String = name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    plain.starts_with("mytpt") || link.is_some_and(|l| host(app).is_some() && host(l) == host(app))
}

/// Made up, to try the bar before the server is there. `now` in UTC.
pub fn sample(now: i64) -> Today {
    let iso = |t: i64| format!("{}T{:02}:{:02}:00Z", Date::of(t).key(), t.rem_euclid(DAY) / 3600, t / 60 % 60);
    let hour = now - now.rem_euclid(1800);
    let ev = |id: &str, title: &str, place: &str, from: i64, len: i64| Event {
        id: id.into(),
        title: title.into(),
        location: place.into(),
        start_at: iso(hour + from * 60),
        end_at: iso(hour + (from + len) * 60),
        link: "/lich-cua-toi".into(),
        ..Default::default()
    };
    let task = |id: &str, title: &str, status: &str, late| Task {
        id: id.into(),
        title: title.into(),
        status: status.into(),
        days_overdue: late,
        can_tick: true,
        link: "/lich-cua-toi".into(),
        ..Default::default()
    };
    Today {
        events: vec![ev("e1", "Họp mẫu buổi sáng", "Phòng họp 1", -150, 60), ev("e2", "Họp mẫu sắp tới", "Phòng họp 2", 60, 60), ev("e3", "Trao đổi mẫu", "", 180, 30)],
        tasks: vec![task("t1", "Việc mẫu quá hạn", "open", 2), task("t2", "Việc mẫu cần làm hôm nay", "open", 0), task("t3", "Việc mẫu số ba", "open", 0), task("t4", "Việc mẫu đã xong", "done", 0)],
        pending: vec![sample_pending(0), sample_pending(2)],
        notices: vec![],
    }
}
/// One of the things that can come in, again and again another one.
pub fn sample_pending(n: usize) -> Pending {
    let (kind, title, sub, can, car) = [
        ("leave", "Nhân viên A xin nghỉ phép", "Cả ngày mai. Lý do: việc gia đình (dữ liệu mẫu)", true, false),
        ("vehicle", "Nhân viên B đề xuất mượn xe", "Ngày mai, 08:00–11:00, đi gặp đối tác (dữ liệu mẫu)", true, true),
        ("signing", "Văn bản chờ anh ký", "Thông báo lịch nghỉ, bản trình (dữ liệu mẫu)", false, false),
        ("test_drive", "Nhân viên C đăng ký lái thử", "Chiều nay, 15:00–15:45 (dữ liệu mẫu)", true, false),
    ][n % 4];
    Pending { kind: kind.into(), id: format!("sample-{n}"), title: title.into(), sub: sub.into(), link: "/".into(), can_decide: can, needs_vehicle: car, version: json!(1) }
}
pub fn sample_vehicles() -> Vec<Vehicle> {
    let v = |id: &str, name: &str, busy, note: &str| Vehicle { id: id.into(), name: name.into(), busy, note: note.into() };
    vec![v("1", "Xe mẫu 1", false, ""), v("2", "Xe mẫu 2", true, "Trùng 09:00"), v("3", "Xe mẫu 3", false, "")]
}

#[cfg(test)]
mod tests {
    use super::*;
    const DAY_ONE: &str = r#"{"now":"2026-12-28T07:00:00Z","extra":1,
        "events":[{"id":"a","source":"agenda","title":"Họp","start_at":"2026-12-28T14:15:00+07:00","end_at":null,"all_day":null,"location":null,"link":"/x"}],
        "tasks":[{"id":"t","source":"agenda","title":"V","status":"open","days_overdue":2,"can_tick":true},{"id":"u","status":"skipped","days_overdue":null},{"id":"w","status":"done","days_overdue":3}],
        "pending":[{"type":"leave","id":"p","title":"Đơn","can_decide":true,"version":"v1"}],"notices":null}"#;
    #[test]
    fn a_day_is_read_with_its_gaps() {
        let t = Today::parse(DAY_ONE).unwrap();
        assert_eq!(t.count(), (2, 3));
        assert!(t.late() && !t.tasks[2].late());
        let start = moment("2026-12-28T07:15:00Z").unwrap();
        assert_eq!(t.events[0].span(), Some((start, start)));
        assert_eq!(t.soon(start - 600, 600).map(|x| x.0), Some(start));
        assert!(t.soon(start - 601, 600).is_none() && t.soon(start + 1, 600).is_none());
        assert!(t.notices.is_empty() && Today::parse("<html>").is_err());
    }
    #[test]
    fn moments_of_every_kind() {
        let t = Date::new(2026, 12, 28).at(7 * 60 + 15);
        for s in ["2026-12-28T07:15:00Z", "2026-12-28T14:15:00+07:00", "2026-12-28T14:15:00.123456+07", "2026-12-28 07:15:00+00", "2026-12-28T02:45-0430", "2026-12-28T07:15"] {
            assert_eq!(moment(s), Some(t), "{s}");
        }
        for s in ["", "2026-12-28", "2026-13-01T00:00Z", "2026-12-28T25:00Z", "2026-12-28Tđđ:00Z", "đđđđđđđđđđđđ"] {
            assert_eq!(moment(s), None, "{s}");
        }
    }
    #[test]
    fn only_what_comes_later_is_news() {
        let (mut told, mut t) = (Told::default(), Today::parse(DAY_ONE).unwrap());
        assert_eq!(told.news(&t), Default::default());
        t.notices.push(Notice { id: "n".into(), ..Default::default() });
        t.pending.push(Pending { id: "q".into(), ..Default::default() });
        let (p, n) = told.news(&t);
        assert_eq!((p.len(), p[0].id.as_str(), n.len()), (1, "q", 1));
        assert_eq!(told.news(&t), Default::default());
        // Something changed in it, so it has to be looked at again.
        t.pending[0].version = json!("v2");
        assert_eq!(told.news(&t).0.len(), 1);
        assert!(told.once("e".into()) && !told.once("e".into()));
    }
    #[test]
    fn links_stay_in_the_app() {
        let app = "https://app.example.vn/";
        assert_eq!(address(app, "/leave/1?a=b").as_deref(), Some("https://app.example.vn/leave/1?a=b"));
        assert_eq!(address(app, "https://app.example.vn/x").as_deref(), Some("https://app.example.vn/x"));
        for l in ["//evil.vn", "https://evil.vn/x", "https://app.example.vn@evil.vn/", "https://app.example.vn.evil.vn/", "/\\evil.vn", "file:///c:/x.exe", "javascript:1", "calc.exe", ""] {
            assert_eq!(address(app, l), None, "{l}");
        }
        assert_eq!(address("", "/x"), None);
        assert!(from_app(app, "My TPT — Toyota", None) && from_app(app, "Edge", Some("https://app.example.vn/a")));
        assert!(!from_app("", "Edge", Some("nothing")) && !from_app(app, "Edge", None) && !from_app(app, "Mail", Some("https://b.vn")));
    }
    #[test]
    fn a_decision_says_everything() {
        let p = sample_pending(1);
        let v = decide(&p, false, "bận", None, "r1");
        assert_eq!(
            (v["op"].as_str(), v["type"].as_str(), v["action"].as_str(), v["note"].as_str(), v["request_id"].as_str()),
            (Some("decide"), Some("vehicle"), Some("reject"), Some("bận"), Some("r1"))
        );
        assert!(v["vehicle_id"].is_null() && v["version"] == 1);
        assert_eq!(decide(&p, true, "", Some("7"), "r")["vehicle_id"], "7");
        assert_eq!(trouble(r#"{"error":"Đã có người xử lý"}"#).as_deref(), Some("Đã có người xử lý"));
        assert_eq!((trouble("x"), trouble("{}")), (None, None));
        assert_eq!(vehicles(r#"{"vehicles":[{"id":"1","name":"X","busy":true,"note":null}]}"#).unwrap().len(), 1);
    }
    #[test]
    fn a_vehicle_always_has_a_name() {
        // As the function `taskbar-agenda` of My TPT answers.
        let all = vehicles(
            r#"{"start_at":"a","end_at":"b","current_vehicle_id":null,"vehicles":[
            {"id":"1","plate":"00A-000.01","type":"Ô tô","seats":5,"status":"san_sang","busy":true,"conflicts":[{"type":"vehicle","person":"A"}]},
            {"id":"2","plate":"00A-000.02","type":null,"seats":null,"status":"dang_bao_duong","busy":false,"conflicts":[]},
            {"id":"3","plate":"","type":"Ô tô","status":"san_sang","busy":false},{"id":"4","name":"X","plate":"Y"},{"id":"5"}]}"#,
        )
        .unwrap();
        let seen: Vec<_> = all.iter().map(|v| (v.id.as_str(), v.name.as_str(), v.busy, v.note.as_str())).collect();
        let want = [("1", "00A-000.01", true, ""), ("2", "00A-000.02", false, "Bảo dưỡng"), ("3", "Ô tô", false, ""), ("4", "X", false, ""), ("5", "Xe chưa có biển số", false, "")];
        assert_eq!(seen, want);
    }
    #[test]
    fn the_sample_is_a_day_like_any_other() {
        let now = moment("2026-12-28T07:20:00Z").unwrap();
        let t = sample(now);
        assert!(t.events.iter().all(|e| e.span().is_some()) && t.late() && t.count() == (1, 4));
    }
}
