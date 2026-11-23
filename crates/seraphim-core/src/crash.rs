//! Crash reports: a text file per crash in the logs folder, written as Seraphim goes
//! down (a Rust panic, or a Windows exception nothing handled), and announced once on
//! the next start.
//!
//! Pure naming and formatting; the app's panic hook and `seraphim-win/crash.rs` (the
//! exception filter) write the files.

/// Report files are `crash-<UTC date and time>.txt`.
pub const PREFIX: &str = "crash-";
const SUFFIX: &str = ".txt";
/// A report already announced is renamed to end in this.
const SEEN_SUFFIX: &str = ".seen.txt";
/// How many reports to keep; older ones are deleted at start.
pub const KEEP: usize = 10;

/// What went wrong, for the report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// "panic", "exception", "freeze" or "hang".
    pub kind: &'static str,
    /// The panic message, or the exception code and what it means.
    pub what: String,
    /// Where: source location, or module + offset of the faulting instruction.
    pub at: String,
    pub thread: String,
    pub version: String,
    pub windows_build: Option<u32>,
    /// Address the executable is loaded at, to turn backtrace addresses into offsets.
    pub exe_base: usize,
    /// The backtrace as captured (names when the .pdb sits next to the .exe).
    pub backtrace: String,
}

/// The report as written to the file. The first line says what happened.
pub fn render(r: &Report) -> String {
    format!(
        "Seraphim crashed: {kind}: {what}\n\
         \n\
         Where:    {at}\n\
         Thread:   {thread}\n\
         Version:  {version}\n\
         Windows:  {build}\n\
         Exe base: {base:#x}\n\
         \n\
         Backtrace (addresses minus the exe base are offsets into seraphim.exe; the\n\
         matching seraphim.pdb is in the build's symbols download):\n\
         {bt}\n",
        kind = r.kind,
        what = r.what,
        at = r.at,
        thread = r.thread,
        version = r.version,
        build = r
            .windows_build
            .map_or_else(|| "unknown".into(), |b| b.to_string()),
        base = r.exe_base,
        bt = r.backtrace.trim_end(),
    )
}

/// Appended to a freeze report when the window answers again.
const RECOVERED: &str = "Recovered after ";

/// The line a freeze report gets when the window answers again after `secs` frozen.
pub fn recovered_note(secs: f64) -> String {
    format!("\n{RECOVERED}{secs:.1} s.\n")
}

/// Whether a freeze report says the window answered again (the run went on).
pub fn recovered(text: &str) -> bool {
    text.lines().any(|l| l.starts_with(RECOVERED))
}

/// The report's first line, without the "Seraphim crashed: " lead.
pub fn summary(text: &str) -> &str {
    let line = text.lines().next().unwrap_or_default();
    line.strip_prefix("Seraphim crashed: ").unwrap_or(line)
}

/// The file name for a crash at `unix_secs` (UTC): `crash-2026-11-23-174500.txt`.
pub fn file_name(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let secs = unix_secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    format!(
        "{PREFIX}{y:04}-{m:02}-{d:02}-{:02}{:02}{:02}{SUFFIX}",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

/// Year, month, day of a day count since 1970-01-01 (Howard Hinnant's algorithm).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

fn is_report(name: &str) -> bool {
    name.starts_with(PREFIX) && name.ends_with(SUFFIX)
}

/// Length of the time in a report name: `2026-11-23-174509`.
const STAMP_LEN: usize = "2026-11-23-174509".len();

/// A report name's time and its number within that second (1 for the first), so reports
/// order by when they were written whether or not `-2` or `.seen` follows the time.
pub fn written_order(name: &str) -> (&str, u32) {
    let stem = name.strip_prefix(PREFIX).unwrap_or(name);
    let stem = stem
        .strip_suffix(SEEN_SUFFIX)
        .or_else(|| stem.strip_suffix(SUFFIX))
        .unwrap_or(stem);
    let (time, rest) = stem.split_at_checked(STAMP_LEN).unwrap_or((stem, ""));
    let n = rest
        .strip_prefix('-')
        .and_then(|n| n.parse().ok())
        .unwrap_or(1);
    (time, n)
}

/// Reports not yet announced, oldest first.
pub fn unseen(names: &[String]) -> Vec<String> {
    let mut v: Vec<String> = names
        .iter()
        .filter(|n| is_report(n) && !n.ends_with(SEEN_SUFFIX))
        .cloned()
        .collect();
    v.sort_by(|a, b| written_order(a).cmp(&written_order(b)));
    v
}

/// The name a report gets once announced.
pub fn seen_name(name: &str) -> String {
    match name.strip_suffix(SUFFIX) {
        Some(stem) if !name.ends_with(SEEN_SUFFIX) => format!("{stem}{SEEN_SUFFIX}"),
        _ => name.to_owned(),
    }
}

/// Reports beyond the newest [`KEEP`], to delete.
pub fn to_prune(names: &[String]) -> Vec<String> {
    let mut v: Vec<&String> = names.iter().filter(|n| is_report(n)).collect();
    v.sort_by(|a, b| written_order(a).cmp(&written_order(b)));
    let extra = v.len().saturating_sub(KEEP);
    v.into_iter().take(extra).cloned().collect()
}

/// What a Windows exception code means, for the report.
pub fn exception_name(code: u32) -> &'static str {
    match code {
        0xC000_0005 => "access violation",
        0xC000_00FD => "stack overflow",
        0xC000_0409 => "fail-fast (stack buffer overrun or abort)",
        0xC000_0374 => "heap corruption",
        0xC000_001D => "illegal instruction",
        0xC000_0094 => "integer divide by zero",
        0xC000_0096 => "privileged instruction",
        0xE06D_7363 => "unhandled C++ exception",
        0x8000_0003 => "breakpoint",
        _ => "exception",
    }
}

/// Written at start and deleted on a clean exit: found at the next start, the last run
/// ended some other way.
pub const RUNNING: &str = "running.txt";

/// The marker's contents: when this run started (Unix seconds) and its process id.
pub fn running_text(unix_secs: u64, pid: u32) -> String {
    format!("{unix_secs} {pid}\n")
}

/// When the run that left the marker started.
pub fn running_since(text: &str) -> Option<u64> {
    text.split_whitespace().next()?.parse().ok()
}

/// The process id of the run that left the marker.
pub fn running_pid(text: &str) -> Option<u32> {
    text.split_whitespace().nth(1)?.parse().ok()
}

/// `unix_secs` as an XML / event-log time: `2026-11-23T17:45:09.000Z`.
pub fn iso_utc(unix_secs: u64) -> String {
    let (y, m, d) = civil_from_days((unix_secs / 86_400) as i64);
    let secs = unix_secs % 86_400;
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

/// What Windows' Application event log says about a crash or hang ("Application Error"
/// event 1000, "Application Hang" event 1002).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsRecord {
    /// The program, e.g. `seraphim.exe`.
    pub app: String,
    /// It stopped responding and was closed, rather than crashed.
    pub hang: bool,
    pub module: Option<String>,
    pub code: Option<u32>,
    pub offset: Option<u64>,
    /// The process that crashed, to tell this run from another copy (the demo).
    pub pid: Option<u32>,
}

/// Reads an event rendered as XML. Recent Windows names its fields
/// (`<Data Name='AppName'>`); older builds list them in a fixed order.
pub fn parse_event(xml: &str) -> Option<WindowsRecord> {
    let event_id: u32 = between(xml, "<EventID", "</EventID>")
        .and_then(|s| s.rsplit('>').next())
        .and_then(|s| s.trim().parse().ok())?;
    let hang = match event_id {
        1000 => false,
        1002 => true,
        _ => return None,
    };
    let mut named: Vec<(Option<String>, String)> = Vec::new();
    let mut rest = xml;
    const DATA: &str = "<Data";
    while let Some(start) = rest.find(DATA) {
        rest = &rest[start + DATA.len()..];
        let Some(close) = rest.find('>') else { break };
        let attrs = &rest[..close];
        let self_closed = attrs.ends_with('/');
        rest = &rest[close + 1..];
        let value = if self_closed {
            String::new()
        } else {
            let end = rest.find("</Data>")?;
            let v = unescape(&rest[..end]);
            rest = &rest[end..];
            v
        };
        let name = attrs.split("Name=").nth(1).map(|n| {
            n.trim_matches(|c| c == '\'' || c == '"' || c == '/' || c == ' ')
                .to_owned()
        });
        named.push((name, value));
    }
    // The old fixed order of event 1000's fields.
    const ORDER: [&str; 9] = [
        "AppName",
        "AppVersion",
        "AppTimeStamp",
        "ModuleName",
        "ModuleVersion",
        "ModuleTimeStamp",
        "ExceptionCode",
        "FaultingOffset",
        "ProcessId",
    ];
    let field = |key: &str| -> Option<String> {
        named
            .iter()
            .find(|(n, _)| n.as_deref() == Some(key))
            .or_else(|| {
                let at = ORDER.iter().position(|k| *k == key)?;
                named
                    .iter()
                    .all(|(n, _)| n.is_none())
                    .then(|| named.get(at))?
            })
            .map(|(_, v)| v.clone())
            .filter(|v| !v.is_empty())
    };
    let hex = |v: String| {
        let v = v.trim_start_matches("0x");
        u64::from_str_radix(v, 16).ok()
    };
    Some(WindowsRecord {
        app: field("AppName")?,
        hang,
        module: if hang { None } else { field("ModuleName") },
        code: if hang {
            None
        } else {
            field("ExceptionCode").and_then(hex).map(|c| c as u32)
        },
        offset: if hang {
            None
        } else {
            field("FaultingOffset").and_then(hex)
        },
        // "ProcessId" in 1000, "ProcessID" in 1002; hexadecimal either way.
        pid: field("ProcessId")
            .or_else(|| field("ProcessID"))
            .and_then(hex)
            .and_then(|p| u32::try_from(p).ok()),
    })
}

fn between<'a>(s: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let a = s.find(start)? + start.len();
    let b = s[a..].find(end)? + a;
    Some(&s[a..b])
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// A report from Windows' own record, for a crash Seraphim couldn't report itself (a
/// stack overflow, a fail-fast abort, a hang).
pub fn from_windows(r: &WindowsRecord, version: &str, windows_build: Option<u32>) -> Report {
    let (kind, what) = if r.hang {
        ("hang", "stopped responding and was closed".to_owned())
    } else {
        let code = r.code.unwrap_or(0);
        (
            "exception",
            format!("{} ({code:#010x})", exception_name(code)),
        )
    };
    Report {
        kind,
        what,
        at: match (&r.module, r.offset) {
            (Some(m), Some(o)) => format!("{m}+{o:#x}"),
            (Some(m), None) => m.clone(),
            _ => "unknown".into(),
        },
        thread: "unknown".into(),
        version: version.to_owned(),
        windows_build,
        exe_base: 0,
        backtrace: "None: from Windows' Application event log (Seraphim couldn't write its \
                    own report)."
            .into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_carry_the_utc_time() {
        assert_eq!(file_name(0), "crash-1970-01-01-000000.txt");
        // 2026-11-23 17:45:09 UTC.
        assert_eq!(file_name(1_795_455_909), "crash-2026-11-23-174509.txt");
        // A leap day.
        assert_eq!(file_name(1_709_164_800), "crash-2024-02-29-000000.txt");
    }

    #[test]
    fn reports_are_announced_once_and_pruned() {
        let names: Vec<String> = [
            "seraphim.2026-11-23.log",
            "crash-2026-11-20-100000.seen.txt",
            "crash-2026-11-23-174509.txt",
            "crash-2026-11-22-080000.txt",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            unseen(&names),
            vec!["crash-2026-11-22-080000.txt", "crash-2026-11-23-174509.txt"]
        );
        assert_eq!(
            seen_name("crash-2026-11-22-080000.txt"),
            "crash-2026-11-22-080000.seen.txt"
        );
        assert_eq!(seen_name("crash-1.seen.txt"), "crash-1.seen.txt");
        assert!(to_prune(&names).is_empty());
        // A second report in the same second comes after the first, seen or not.
        let same: Vec<String> = [
            "crash-2026-11-23-174509-2.txt",
            "crash-2026-11-23-174509.seen.txt",
            "crash-2026-11-23-174509-10.txt",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            unseen(&same),
            vec![
                "crash-2026-11-23-174509-2.txt",
                "crash-2026-11-23-174509-10.txt"
            ]
        );
        assert!(written_order(&same[0]) > written_order("crash-2026-11-23-174509.txt"));
        let many: Vec<String> = (0..13).map(|i| file_name(i * 1000)).collect();
        assert_eq!(to_prune(&many), many[..3].to_vec());
    }

    #[test]
    fn windows_crash_records_are_read() {
        let named = "<Event><System><Provider Name='Application Error'/>\
            <EventID Qualifiers='0'>1000</EventID></System><EventData>\
            <Data Name='AppName'>seraphim.exe</Data><Data Name='AppVersion'>0.1.0.0</Data>\
            <Data Name='ModuleName'>nvwgf2umx.dll</Data>\
            <Data Name='ExceptionCode'>c00000fd</Data>\
            <Data Name='FaultingOffset'>00000000001a2b3c</Data><Data Name='Empty'/>\
            <Data Name='ProcessId'>0x2a3c</Data></EventData></Event>";
        let r = parse_event(named).unwrap();
        assert_eq!(r.app, "seraphim.exe");
        assert_eq!(r.module.as_deref(), Some("nvwgf2umx.dll"));
        assert_eq!(
            (r.code, r.offset, r.hang),
            (Some(0xC000_00FD), Some(0x1a_2b3c), false)
        );
        assert_eq!(r.pid, Some(0x2a3c));
        let rep = from_windows(&r, "0.1.0", Some(26100));
        assert_eq!(rep.what, "stack overflow (0xc00000fd)");
        assert_eq!(rep.at, "nvwgf2umx.dll+0x1a2b3c");
        // Older Windows: the same fields, unnamed, in a fixed order.
        let old = "<Event><System><EventID>1000</EventID></System><EventData>\
            <Data>seraphim.exe</Data><Data>0.1.0.0</Data><Data>65a0</Data>\
            <Data>seraphim.exe</Data><Data>0.1.0.0</Data><Data>65a0</Data>\
            <Data>c0000409</Data><Data>0000000000012345</Data><Data>1f4</Data>\
            </EventData></Event>";
        let r = parse_event(old).unwrap();
        assert_eq!(
            (r.code, r.offset, r.pid),
            (Some(0xC000_0409), Some(0x12345), Some(500))
        );
        // A hang.
        let hang = "<Event><System><EventID>1002</EventID></System><EventData>\
            <Data Name='AppName'>seraphim.exe</Data><Data Name='ProcessID'>a0</Data>\
            </EventData></Event>";
        let r = parse_event(hang).unwrap();
        assert!(r.hang);
        assert_eq!(r.pid, Some(160));
        assert_eq!(from_windows(&r, "0.1.0", None).kind, "hang");
        // Other events aren't crashes.
        assert_eq!(
            parse_event("<Event><System><EventID>1001</EventID></System></Event>"),
            None
        );
    }

    #[test]
    fn the_running_marker_and_times() {
        assert_eq!(
            running_since(&running_text(1_795_455_909, 42)),
            Some(1_795_455_909)
        );
        assert_eq!(running_pid(&running_text(1_795_455_909, 42)), Some(42));
        assert_eq!(running_since("junk"), None);
        assert_eq!(iso_utc(1_795_455_909), "2026-11-23T17:45:09.000Z");
    }

    #[test]
    fn a_freeze_report_says_when_it_recovered() {
        let mut text = render(&Report {
            kind: "freeze",
            what: "the window stopped responding".into(),
            at: "unknown".into(),
            thread: "main".into(),
            version: "0.1.0".into(),
            windows_build: None,
            exe_base: 0,
            backtrace: String::new(),
        });
        assert!(!recovered(&text));
        text.push_str(&recovered_note(7.25));
        assert!(recovered(&text));
        assert!(summary(&text).starts_with("freeze"));
    }

    #[test]
    fn exception_codes_are_named() {
        assert_eq!(exception_name(0xC000_0005), "access violation");
        assert_eq!(exception_name(0x1234), "exception");
    }

    #[test]
    fn the_first_line_says_what_happened() {
        let text = render(&Report {
            kind: "panic",
            what: "index out of bounds".into(),
            at: "crates/seraphim-app/src/views/canvas.rs:12:5".into(),
            thread: "main".into(),
            version: "0.1.0".into(),
            windows_build: Some(26100),
            exe_base: 0x7ff6_0000_0000,
            backtrace: "   0: foo\n".into(),
        });
        assert_eq!(summary(&text), "panic: index out of bounds");
        assert!(text.contains("Windows:  26100") && text.contains("0x7ff600000000"));
    }
}
