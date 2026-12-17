//! RFC 3987 component syntax only. Never resolve, decode or normalize an IRI.
fn component(s: &str, extra: &str, query: bool) -> bool {
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '%' {
            if !(0..2).all(|_| chars.next().is_some_and(|x| x.is_ascii_hexdigit())) {
                return false;
            }
        } else if c.is_ascii() {
            if !c.is_ascii_alphanumeric() && !"-._~!$&'()*+,;=".contains(c) && !extra.contains(c) {
                return false;
            }
        } else {
            let n = c as u32;
            let ucs = matches!(n, 0xa0..=0xd7ff | 0xf900..=0xfdcf | 0xfdf0..=0xffef
                | 0x10000..=0xdfffd | 0xe1000..=0xefffd);
            let private = matches!(n, 0xe000..=0xf8ff | 0xf0000..=0x10fffd);
            if n & 0xffff >= 0xfffe || !(ucs || query && private) {
                return false;
            }
        }
    }
    true
}

fn authority(s: &str) -> bool {
    let host = if let Some((user, host)) = s.split_once('@') {
        if !component(user, ":", false) {
            return false;
        }
        host
    } else {
        s
    };
    let port = if let Some(addr) = host.strip_prefix('[') {
        let Some((literal, tail)) = addr.split_once(']') else {
            return false;
        };
        let future = literal
            .strip_prefix(['v', 'V'])
            .and_then(|v| v.split_once('.'))
            .is_some_and(|(v, a)| {
                !v.is_empty()
                    && v.bytes().all(|b| b.is_ascii_hexdigit())
                    && !a.is_empty()
                    && a.is_ascii()
                    && !a.contains('%')
                    && component(a, ":", false)
            });
        if !future && literal.parse::<std::net::Ipv6Addr>().is_err() {
            return false;
        }
        if tail.is_empty() {
            return true;
        }
        let Some(port) = tail.strip_prefix(':') else {
            return false;
        };
        port
    } else {
        let (name, port) = host.split_once(':').unwrap_or((host, ""));
        if !component(name, "", false) {
            return false;
        }
        port
    };
    port.bytes().all(|b| b.is_ascii_digit())
}

pub(super) fn absolute(s: &str) -> bool {
    let Some((scheme, rest)) = s.split_once(':') else {
        return false;
    };
    if rest.is_empty()
        || !scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        || !scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b))
    {
        return false;
    }
    let (rest, fragment) = rest.split_once('#').unwrap_or((rest, ""));
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let path = if let Some(s) = path.strip_prefix("//") {
        let (host, path) = s.split_once('/').unwrap_or((s, ""));
        if !authority(host) {
            return false;
        }
        path
    } else {
        path
    };
    component(path, ":@/", false)
        && component(query, ":@/?", true)
        && component(fragment, ":@/?", false)
}
