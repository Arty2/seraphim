//! Asking the running Seraphim to act, from `seraphim-cli` (a Stream Deck button, a
//! script): black out a screen, show a pattern, mark an audience screen, run a countdown,
//! load a profile.
//!
//! One JSON request line, one JSON reply line, over a local named pipe that rejects
//! remote clients (`seraphim-win::instance`). The CLI itself still changes nothing: the
//! app does, by its usual rules. Pure: parsing and the wire format, tested here.

use serde::{Deserialize, Serialize};

/// Which screens a request is for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// By display number, as Identify shows it.
    Number(u32),
    /// By monitor id (`seraphim-cli monitors`).
    Id(String),
    /// Every screen.
    All,
    /// The screens marked as the audience's.
    Audience,
}

/// On, off, or the other way round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Switch {
    On,
    Off,
    Toggle,
}

/// What to do with a screen's clock or countdown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "do")]
pub enum Timer {
    /// A countdown of this many seconds, started now.
    Start {
        secs: i64,
    },
    /// A countdown to this time of day (minutes after midnight), started now.
    To {
        minute_of_day: u32,
    },
    /// The clock.
    Clock,
    /// Pause, or resume.
    Pause,
    Reset,
    Message {
        text: String,
    },
    /// Take it away.
    Off,
}

/// One request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "command")]
pub enum Request {
    Blackout {
        target: Target,
        state: Switch,
    },
    /// A test pattern by name (`colour_bars`, `grid`, …), or none.
    Pattern {
        target: Target,
        pattern: Option<String>,
    },
    Audience {
        target: Target,
        state: Switch,
    },
    Timer {
        target: Target,
        timer: Timer,
    },
    ProfileLoad {
        name: String,
    },
    /// What every screen shows now (for scripts and tests).
    State,
    /// One screen as Seraphim draws it, saved as a PNG at `path` (absolute, new: an
    /// existing file is never replaced).
    Screenshot {
        target: Target,
        path: String,
    },
}

/// The request as sent: the contract's version and the request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Envelope {
    pub version: u32,
    #[serde(flatten)]
    pub request: Request,
}

/// The answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub version: u32,
    pub ok: bool,
    /// `not_found` (no such screen or profile) or `failed`, with why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<(String, String)>,
    /// What was asked for, when a request returns something (`state`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

/// The wire format's version.
pub const VERSION: u32 = 1;

impl Reply {
    /// Done.
    pub fn ok() -> Self {
        Self {
            version: VERSION,
            ok: true,
            error: None,
            data: None,
        }
    }

    /// Done, with what was asked for.
    pub fn with(data: serde_json::Value) -> Self {
        Self {
            data: Some(data),
            ..Self::ok()
        }
    }

    /// No such screen, pattern or profile; `why` says which.
    pub fn not_found(why: impl Into<String>) -> Self {
        Self {
            version: VERSION,
            ok: false,
            error: Some(("not_found".into(), why.into())),
            data: None,
        }
    }

    /// It couldn't be done; `why` says why.
    pub fn failed(why: impl Into<String>) -> Self {
        Self {
            version: VERSION,
            ok: false,
            error: Some(("failed".into(), why.into())),
            data: None,
        }
    }
}

/// `2`, `all`, `audience`, or a monitor id.
pub fn parse_target(s: &str) -> Target {
    match s {
        "all" => Target::All,
        "audience" => Target::Audience,
        _ => s
            .parse::<u32>()
            .map_or_else(|_| Target::Id(s.to_owned()), Target::Number),
    }
}

fn parse_switch(s: Option<&str>) -> Result<Switch, String> {
    match s {
        None | Some("toggle") => Ok(Switch::Toggle),
        Some("on") => Ok(Switch::On),
        Some("off") => Ok(Switch::Off),
        Some(o) => Err(format!("{o}: on, off or toggle")),
    }
}

/// `15m`, `90s`, `1h`, `1h30m`, or plain minutes (`15`).
pub fn parse_duration(s: &str) -> Option<i64> {
    if let Ok(m) = s.parse::<i64>() {
        return (m > 0).then(|| m.checked_mul(60)).flatten();
    }
    let mut total = 0i64;
    let mut num = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            num.push(c);
            continue;
        }
        let n: i64 = num.parse().ok()?;
        num.clear();
        let unit = match c {
            'h' => 3600,
            'm' => 60,
            's' => 1,
            _ => return None,
        };
        total = total.checked_add(n.checked_mul(unit)?)?;
    }
    (num.is_empty() && total > 0).then_some(total)
}

/// `18:30` or `24:00` → minutes after midnight.
pub fn parse_time(s: &str) -> Option<u32> {
    let (h, m) = s.split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h <= 24 && m < 60 && h * 60 + m <= 24 * 60).then_some(h * 60 + m)
}

/// A request from command-line words (`blackout 2 on`, `timer 1 start 15m`).
///
/// # Errors
///
/// When the words aren't a request; the message says what was expected.
pub fn parse(words: &[String]) -> Result<Request, String> {
    let w: Vec<&str> = words.iter().map(String::as_str).collect();
    match w.as_slice() {
        ["blackout", t, rest @ ..] if rest.len() <= 1 => Ok(Request::Blackout {
            target: parse_target(t),
            state: parse_switch(rest.first().copied())?,
        }),
        ["audience", t, rest @ ..] if rest.len() <= 1 => Ok(Request::Audience {
            target: parse_target(t),
            state: parse_switch(rest.first().copied())?,
        }),
        ["pattern", t, p] => Ok(Request::Pattern {
            target: parse_target(t),
            pattern: (*p != "off").then(|| (*p).to_owned()),
        }),
        ["profile", "load", name] => Ok(Request::ProfileLoad {
            name: (*name).to_owned(),
        }),
        ["state"] => Ok(Request::State),
        ["screenshot", t, path] => Ok(Request::Screenshot {
            target: parse_target(t),
            path: (*path).to_owned(),
        }),
        ["timer", t, rest @ ..] => {
            let timer = match rest {
                ["start", d] => Timer::Start {
                    secs: parse_duration(d).ok_or_else(|| format!("{d}: a length like 15m"))?,
                },
                ["to", at] => Timer::To {
                    minute_of_day: parse_time(at)
                        .ok_or_else(|| format!("{at}: a time like 18:30"))?,
                },
                ["clock"] => Timer::Clock,
                ["pause"] => Timer::Pause,
                ["reset"] => Timer::Reset,
                ["off"] => Timer::Off,
                ["message", text @ ..] => Timer::Message {
                    text: text.join(" "),
                },
                _ => {
                    return Err(
                        "timer <monitor> start 15m | to 18:30 | clock | pause | reset | message … | off"
                            .into(),
                    );
                }
            };
            Ok(Request::Timer {
                target: parse_target(t),
                timer,
            })
        }
        _ => {
            Err("blackout | pattern | audience | timer | profile load | state | screenshot".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(s: &str) -> Vec<String> {
        s.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn parses_requests() {
        assert_eq!(
            parse(&words("blackout 2 on")),
            Ok(Request::Blackout {
                target: Target::Number(2),
                state: Switch::On
            })
        );
        assert_eq!(
            parse(&words("blackout audience")),
            Ok(Request::Blackout {
                target: Target::Audience,
                state: Switch::Toggle
            })
        );
        assert_eq!(
            parse(&words("timer 1 start 1h30m")),
            Ok(Request::Timer {
                target: Target::Number(1),
                timer: Timer::Start { secs: 5400 }
            })
        );
        assert_eq!(
            parse(&words("timer DEL-1 to 24:00")),
            Ok(Request::Timer {
                target: Target::Id("DEL-1".into()),
                timer: Timer::To {
                    minute_of_day: 1440
                }
            })
        );
        assert_eq!(
            parse(&words("pattern all off")),
            Ok(Request::Pattern {
                target: Target::All,
                pattern: None
            })
        );
        parse(&words("timer 1 start soon")).unwrap_err();
        parse(&words("blackout 2 maybe")).unwrap_err();
        parse(&words("dance")).unwrap_err();
        assert_eq!(parse(&words("state")), Ok(Request::State));
        assert_eq!(
            parse(&words("screenshot 2 C:/t/a.png")),
            Ok(Request::Screenshot {
                target: Target::Number(2),
                path: "C:/t/a.png".into()
            })
        );
        parse(&words("screenshot 2")).unwrap_err();
    }

    #[test]
    fn durations_and_times() {
        assert_eq!(parse_duration("15"), Some(900));
        assert_eq!(parse_duration("90s"), Some(90));
        assert_eq!(parse_duration("2h"), Some(7200));
        assert_eq!(parse_duration("1h5"), None);
        assert_eq!(parse_duration("200000000000000000"), None, "no overflow");
        assert_eq!(parse_time("18:30"), Some(1110));
        assert_eq!(parse_time("24:01"), None);
    }

    #[test]
    fn wire_round_trips() {
        let e = Envelope {
            version: VERSION,
            request: Request::Timer {
                target: Target::Audience,
                timer: Timer::Message { text: "Q&A".into() },
            },
        };
        let line = serde_json::to_string(&e).unwrap();
        assert!(!line.contains('\n'));
        assert_eq!(serde_json::from_str::<Envelope>(&line).unwrap(), e);
        let r = Reply::with(serde_json::json!({"screens": []}));
        let back: Reply = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(back, r);
        let old: Reply = serde_json::from_str(r#"{"version":1,"ok":true}"#).unwrap();
        assert_eq!(old, Reply::ok(), "replies without data still read");
        let r = Reply::not_found("no monitor 9");
        let back: Reply = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(back, r);
    }
}
