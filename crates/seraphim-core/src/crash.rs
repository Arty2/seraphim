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
    /// "panic" or "exception".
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

/// Reports not yet announced, oldest first.
pub fn unseen(names: &[String]) -> Vec<String> {
    let mut v: Vec<String> = names
        .iter()
        .filter(|n| is_report(n) && !n.ends_with(SEEN_SUFFIX))
        .cloned()
        .collect();
    v.sort();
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
    // The date sorts the same whether or not ".seen" follows it.
    v.sort();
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
        let many: Vec<String> = (0..13).map(|i| file_name(i * 1000)).collect();
        assert_eq!(to_prune(&many), many[..3].to_vec());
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
