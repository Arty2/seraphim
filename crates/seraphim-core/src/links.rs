//! Web links shown in little room: the host whole, as the browser would read it, and the
//! end that tells one video from another.
//!
//! A shortened link must not mislead: `https://youtube.com@evil.example/watch` goes to
//! `evil.example`, and `https://раураl.com` is not `paypal.com`. So the host shown is the
//! one the link really goes to (what's before an `@` is dropped), with an international
//! name in its `xn--` form, and it's never cut but from its start (which keeps the part
//! that names who owns it).

/// The host a link goes to, as shown; `None` when it isn't a link with a host.
///
/// Lower case, without a name and password before it, its port, a trailing dot or a
/// leading `www.`; a name with letters beyond ASCII in its `xn--` form.
pub fn host(link: &str) -> Option<String> {
    let (authority, _) = split(link)?;
    // What's before the last `@` is a user name (and password), not where it goes.
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(v6) = host_port.strip_prefix('[') {
        // An IPv6 address, in brackets: kept as it is.
        return v6
            .split_once(']')
            .map(|(a, _)| format!("[{}]", a.to_ascii_lowercase()));
    } else {
        match host_port.rsplit_once(':') {
            Some((h, port)) if port.chars().all(|c| c.is_ascii_digit()) => h,
            _ => host_port,
        }
    };
    let host = host.trim_end_matches('.').to_lowercase();
    if host.is_empty() {
        return None;
    }
    let labels: Option<Vec<String>> = host
        .split('.')
        .map(|label| {
            if label.is_ascii() {
                Some(label.to_owned())
            } else {
                punycode(label).map(|p| format!("xn--{p}"))
            }
        })
        .collect();
    let host = labels?.join(".");
    Some(
        host.strip_prefix("www.")
            .map_or(host.clone(), str::to_owned),
    )
}

/// `link` in about `max` characters, its host always readable.
///
/// Its host, then as much of the rest as fits; when it doesn't, `…` and the end that
/// names the video (a YouTube `v=`, else the last part of the path, a file's name). A host
/// longer than `max` keeps its end. Not a link: as it is.
pub fn short_link(link: &str, max: usize) -> String {
    let Some(host) = host(link) else {
        return clean(link);
    };
    let Some((_, rest)) = split(link) else {
        return clean(link);
    };
    // The path and the query, without a fragment (it isn't sent).
    let rest = rest.split('#').next().unwrap_or("");
    let rest = clean(rest);
    let rest = if rest == "/" { String::new() } else { rest };
    let whole = format!("{host}{rest}");
    if whole.chars().count() <= max {
        return whole;
    }
    let host_len = host.chars().count();
    // The host alone over the room: its end, which names who owns it.
    if host_len + 2 > max {
        return if host_len <= max {
            host
        } else {
            format!("…{}", tail(&host, max.saturating_sub(1).max(1)))
        };
    }
    let (path, query) = rest.split_once('?').unwrap_or((rest.as_str(), ""));
    let end = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("v="))
        .filter(|v| !v.is_empty())
        .map(|v| format!("?v={v}"))
        .or_else(|| {
            path.split(['/', '\\'])
                .rfind(|s| !s.is_empty())
                .map(|s| format!("/{s}"))
        })
        .unwrap_or_default();
    let room = max - host_len;
    let end_len = end.chars().count();
    // `host/…/end`, `host/…?v=id`, or the end's own end when even that's too long.
    if end_len + 2 <= room {
        format!("{host}/…{end}")
    } else {
        format!("{host}/…{}", tail(&end, room.saturating_sub(2)))
    }
}

/// The link split after its scheme: the authority (host, and any user name and port),
/// and the rest. The authority ends where a browser ends it: at `/`, `?`, `#` or `\`.
fn split(link: &str) -> Option<(&str, &str)> {
    let t = link.trim();
    let (scheme, rest) = t.split_once("://")?;
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let end = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
    Some(rest.split_at(end))
}

/// The last `n` characters of `s`.
fn tail(s: &str, n: usize) -> String {
    let count = s.chars().count();
    s.chars().skip(count.saturating_sub(n)).collect()
}

/// `s` with control and direction-changing characters shown as `�`: a right-to-left
/// override could make `exe.mp4` read as `4pm.exe`.
fn clean(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_control()
                || matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
            {
                '\u{FFFD}'
            } else {
                c
            }
        })
        .collect()
}

/// RFC 3492's Punycode of one label (without its `xn--`); `None` if it overflows.
fn punycode(label: &str) -> Option<String> {
    const BASE: u32 = 36;
    const T_MIN: u32 = 1;
    const T_MAX: u32 = 26;
    const SKEW: u32 = 38;
    const DAMP: u32 = 700;
    const INITIAL_BIAS: u32 = 72;
    const INITIAL_N: u32 = 128;
    fn adapt(delta: u32, points: u32, first: bool) -> u32 {
        let mut delta = if first { delta / DAMP } else { delta / 2 };
        delta += delta / points;
        let mut k = 0;
        while delta > ((BASE - T_MIN) * T_MAX) / 2 {
            delta /= BASE - T_MIN;
            k += BASE;
        }
        k + (BASE - T_MIN + 1) * delta / (delta + SKEW)
    }
    fn digit(d: u32) -> char {
        // 0–25: a–z, 26–35: 0–9.
        char::from(if d < 26 {
            b'a' + d as u8
        } else {
            b'0' + (d - 26) as u8
        })
    }
    let input: Vec<u32> = label.chars().map(u32::from).collect();
    let mut out: String = label.chars().filter(char::is_ascii).collect();
    let basic = u32::try_from(out.len()).ok()?;
    if basic > 0 {
        out.push('-');
    }
    let (mut n, mut delta, mut bias, mut handled) = (INITIAL_N, 0u32, INITIAL_BIAS, basic);
    let total = u32::try_from(input.len()).ok()?;
    while handled < total {
        let m = input.iter().copied().filter(|&c| c >= n).min()?;
        delta = delta.checked_add((m - n).checked_mul(handled + 1)?)?;
        n = m;
        for &c in &input {
            if c < n {
                delta = delta.checked_add(1)?;
            }
            if c == n {
                let mut q = delta;
                let mut k = BASE;
                loop {
                    let t = if k <= bias {
                        T_MIN
                    } else if k >= bias + T_MAX {
                        T_MAX
                    } else {
                        k - bias
                    };
                    if q < t {
                        break;
                    }
                    out.push(digit(t + (q - t) % (BASE - t)));
                    q = (q - t) / (BASE - t);
                    k += BASE;
                }
                out.push(digit(q));
                bias = adapt(delta, handled + 1, handled == basic);
                delta = 0;
                handled += 1;
            }
        }
        delta = delta.checked_add(1)?;
        n = n.checked_add(1)?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_is_where_it_really_goes() {
        assert_eq!(
            host("https://www.YouTube.com/watch?v=x").as_deref(),
            Some("youtube.com")
        );
        // A user name before `@` dresses a link up as another site.
        assert_eq!(
            host("https://youtube.com@evil.example/watch").as_deref(),
            Some("evil.example")
        );
        assert_eq!(
            host("https://youtube.com:pw@evil.example:8080/").as_deref(),
            Some("evil.example")
        );
        // A backslash ends the host, as browsers read it.
        assert_eq!(
            host("https://evil.example\\@youtube.com/").as_deref(),
            Some("evil.example")
        );
        assert_eq!(host("https://vimeo.com./1").as_deref(), Some("vimeo.com"));
        assert_eq!(host("https://[::1]:8080/a").as_deref(), Some("[::1]"));
        assert_eq!(host("not a link"), None);
        assert_eq!(host("https:///path"), None);
    }

    #[test]
    fn international_names_show_in_their_ascii_form() {
        // Cyrillic letters that look like "paypal".
        let h = host("https://раураl.com/").unwrap_or_default();
        assert!(h.starts_with("xn--") && h.ends_with(".com"), "{h}");
        assert_ne!(h, "paypal.com");
        // RFC 3492's own examples.
        assert_eq!(punycode("bücher").as_deref(), Some("bcher-kva"));
        assert_eq!(punycode("münchen").as_deref(), Some("mnchen-3ya"));
        assert_eq!(
            host("https://Bücher.example/").as_deref(),
            Some("xn--bcher-kva.example")
        );
    }

    #[test]
    fn a_long_link_keeps_its_host_and_its_end() {
        let yt = "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL0123456789abcdef&index=3";
        assert_eq!(short_link(yt, 32), "youtube.com/…?v=dQw4w9WgXcQ");
        let file = "https://media.example.org/videos/2026/december/keynote-final-v3.mp4";
        assert_eq!(
            short_link(file, 44),
            "media.example.org/…/keynote-final-v3.mp4"
        );
        // Short enough: whole, without the scheme or the fragment.
        assert_eq!(
            short_link("https://vimeo.com/123456#t=10", 40),
            "vimeo.com/123456"
        );
        assert_eq!(short_link("https://youtu.be/", 40), "youtu.be");
        // The end cut from its start when even it doesn't fit.
        let s = short_link(file, 30);
        assert!(
            s.starts_with("media.example.org/…") && s.ends_with("v3.mp4"),
            "{s}"
        );
        assert!(s.chars().count() <= 30, "{s}");
    }

    #[test]
    fn a_dressed_up_link_shows_its_real_host() {
        let s = short_link("https://youtube.com@evil.example/watch?v=abc", 60);
        assert!(s.starts_with("evil.example"), "{s}");
        assert!(!s.contains("youtube"), "{s}");
    }

    #[test]
    fn a_host_longer_than_the_room_keeps_its_end() {
        let s = short_link(
            "https://youtube.com.a-very-long-subdomain.evil.example/x",
            20,
        );
        assert!(s.starts_with('…') && s.ends_with("evil.example"), "{s}");
    }

    #[test]
    fn direction_tricks_are_shown() {
        let s = short_link("https://example.com/\u{202E}4pm.exe", 60);
        assert!(s.contains('\u{FFFD}') && !s.contains('\u{202E}'), "{s}");
        let s = short_link("https://example.com/\u{061C}4pm.exe", 60);
        assert!(s.contains('\u{FFFD}') && !s.contains('\u{061C}'), "{s}");
    }
}
