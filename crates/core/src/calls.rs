//! What an app wants from the user, said in a word or two beside its icon.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Its button flashes, and nothing is known besides.
    Flash,
    /// Somebody wrote.
    News,
    /// An assistant is through with its work.
    Done,
    /// An assistant cannot go on without the user.
    Waits,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Call {
    pub why: Why,
    pub count: usize,
}

/// Is it an assistant that works while the user does something else?
pub fn assistant(id: &str, name: &str) -> bool {
    let of = |s: &str| ["claude", "codex", "chatgpt", "t3 code"].iter().any(|a| s.to_lowercase().contains(a));
    of(name) || of(id) && !id.contains("_crx_")
}
/// Is it for writing to people? Then a flash means a message.
pub fn chat(id: &str, name: &str) -> bool {
    let s = format!("{id} {name}").to_lowercase();
    ["zalo", "viber", "telegram", "messenger", "whatsapp", "discord", "slack", "skype", "teams"].iter().any(|c| s.contains(c))
}

/// Why a notification came. The words are those of Claude in Vietnamese and English.
pub fn why(assistant: bool, title: &str, body: &str) -> Why {
    if !assistant {
        return Why::News;
    }
    let s = format!("{title}\n{body}").to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| s.contains(w));
    if has(&["cần quyền", "đang chờ", "chờ bạn", "cần phản hồi", "cần bạn", "waiting for", "needs your", "need your", "permission", "allow claude"]) {
        Why::Waits
    } else if has(&["hoàn tất", "đã xong", "hoàn thành", "finished", "complete", "is done"]) {
        Why::Done
    } else {
        Why::News
    }
}

impl Call {
    /// One more came. What waits for the user is not hidden by something less urgent.
    pub fn and(was: Option<Call>, why: Why) -> Call {
        match was {
            Some(c) if c.why == why => Call { why, count: c.count + 1 },
            Some(c) if c.why == Why::Waits => c,
            _ => Call { why, count: 1 },
        }
    }
    pub fn words(&self, chat: bool) -> String {
        match (self.why, self.count) {
            (Why::Flash, _) if chat => "Tin mới".into(),
            (Why::Flash, _) => "Gọi anh".into(),
            (Why::News, 0 | 1) => "Tin mới".into(),
            (Why::News, n @ 2..=99) => format!("{n} tin mới"),
            (Why::News, _) => "99+ tin mới".into(),
            (Why::Done, _) => "Đã xong".into(),
            (Why::Waits, _) => "Chờ anh".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn claude_waiting_is_not_claude_done() {
        for (title, body, want) in [
            ("Claude", "Claude đã hoàn tất phản hồi", Why::Done),
            ("Một cuộc trò chuyện", "Claude cần quyền để tiếp tục sử dụng", Why::Waits),
            ("Một cuộc trò chuyện", "Claude đang chờ bạn nhập", Why::Waits),
            ("Một cuộc trò chuyện", "Claude cần phản hồi của bạn để tiếp tục", Why::Waits),
            ("Claude is waiting for you · repo", "Allow Claude to run a command", Why::Waits),
            ("Claude", "Something else", Why::News),
        ] {
            assert_eq!(why(true, title, body), want, "{body}");
        }
        assert_eq!(why(false, "Bạn", "đang chờ ở cổng"), Why::News, "only assistants wait like this");
    }
    #[test]
    fn who_is_who() {
        assert!(assistant("Claude_pzs8sxrjxfjjc!Claude", "Claude") && !assistant("com.vng.zalo", "Zalo"));
        assert!(chat("com.vng.zalo", "Zalo") && !chat("Chrome", "Google Chrome"));
    }
    #[test]
    fn messages_add_up_and_waiting_stays() {
        let one = Call::and(None, Why::News);
        assert_eq!(one.words(true), "Tin mới");
        assert_eq!(Call::and(Some(one), Why::News).words(true), "2 tin mới");
        let waits = Call::and(Some(Call::and(None, Why::Done)), Why::Waits);
        assert_eq!(waits.words(false), "Chờ anh");
        assert_eq!(Call::and(Some(waits), Why::Done), waits);
    }
}
