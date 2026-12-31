//! The options of cURL.
//!
//! The lists contain the options of `curl --help all` in the version 8.7.1 of macOS, and the
//! ones of later versions.

/// The short options, and their long names.
const SHORT: &[(char, &str)] = &[
    ('#', "progress-bar"),
    (':', "next"),
    ('0', "http1.0"),
    ('1', "tlsv1"),
    ('2', "sslv2"),
    ('3', "sslv3"),
    ('4', "ipv4"),
    ('6', "ipv6"),
    ('A', "user-agent"),
    ('B', "use-ascii"),
    ('C', "continue-at"),
    ('D', "dump-header"),
    ('E', "cert"),
    ('F', "form"),
    ('G', "get"),
    ('H', "header"),
    ('I', "head"),
    ('J', "remote-header-name"),
    ('K', "config"),
    ('L', "location"),
    ('M', "manual"),
    ('N', "no-buffer"),
    ('O', "remote-name"),
    ('P', "ftp-port"),
    ('Q', "quote"),
    ('R', "remote-time"),
    ('S', "show-error"),
    ('T', "upload-file"),
    ('U', "proxy-user"),
    ('V', "version"),
    ('X', "request"),
    ('Y', "speed-limit"),
    ('Z', "parallel"),
    ('a', "append"),
    ('b', "cookie"),
    ('c', "cookie-jar"),
    ('d', "data"),
    ('e', "referer"),
    ('f', "fail"),
    ('g', "globoff"),
    ('h', "help"),
    ('i', "include"),
    ('j', "junk-session-cookies"),
    ('k', "insecure"),
    ('l', "list-only"),
    ('m', "max-time"),
    ('n', "netrc"),
    ('o', "output"),
    ('p', "proxytunnel"),
    ('q', "disable"),
    ('r', "range"),
    ('s', "silent"),
    ('t', "telnet-option"),
    ('u', "user"),
    ('v', "verbose"),
    ('w', "write-out"),
    ('x', "proxy"),
    ('y', "speed-time"),
    ('z', "time-cond"),
];
/// The long options with a value. Without the list, the value would look like the URL.
#[rustfmt::skip]
const WITH_VALUE: &[&str] = &[
    "abstract-unix-socket", "alt-svc", "aws-sigv4", "cacert", "capath", "cert", "cert-type",
    "ciphers", "config", "connect-timeout", "connect-to", "continue-at", "cookie",
    "cookie-jar", "create-file-mode", "crlfile", "curves", "data", "data-ascii",
    "data-binary", "data-raw", "data-urlencode", "delegation", "dns-interface",
    "dns-ipv4-addr", "dns-ipv6-addr", "dns-servers", "doh-url", "dump-header", "ech",
    "egd-file", "engine", "etag-compare", "etag-save", "expect100-timeout", "form",
    "form-string", "ftp-account", "ftp-alternative-to-user", "ftp-method", "ftp-port",
    "ftp-ssl-ccc-mode", "happy-eyeballs-timeout-ms", "haproxy-clientip", "header", "help",
    "hostpubmd5", "hostpubsha256", "hsts", "interface", "ip-tos", "ipfs-gateway", "json",
    "keepalive-cnt", "keepalive-time", "key", "key-type", "knownhosts", "krb", "libcurl",
    "limit-rate", "local-port", "login-options", "mail-auth", "mail-from", "mail-rcpt",
    "max-filesize", "max-redirs", "max-time", "netrc-file", "noproxy", "oauth2-bearer",
    "output", "output-dir", "parallel-max", "parallel-max-host", "pass", "pinnedpubkey",
    "preproxy", "proto", "proto-default", "proto-redir", "proxy", "proxy-cacert",
    "proxy-capath", "proxy-cert", "proxy-cert-type", "proxy-ciphers", "proxy-crlfile",
    "proxy-header", "proxy-key", "proxy-key-type", "proxy-pass", "proxy-pinnedpubkey",
    "proxy-service-name", "proxy-tls13-ciphers", "proxy-tlsauthtype", "proxy-tlspassword",
    "proxy-tlsuser", "proxy-user", "proxy1.0", "pubkey", "quote", "random-file", "range",
    "rate", "referer", "request", "request-target", "resolve", "retry", "retry-delay",
    "retry-max-time", "sasl-authzid", "service-name", "sigalgs", "socks4", "socks4a",
    "socks5", "socks5-gssapi-service", "socks5-hostname", "speed-limit", "speed-time",
    "stderr", "telnet-option", "tftp-blksize", "time-cond", "tls-max", "tls13-ciphers",
    "tlsauthtype", "tlspassword", "tlsuser", "trace", "trace-ascii", "trace-config",
    "unix-socket", "upload-file", "upload-flags", "url", "url-query", "user", "user-agent",
    "variable", "vlan-priority", "write-out",
];
/// The options that have no effect on the content and on the receiver of the request. They
/// change the output, the limits, the repetition, or the version of a protocol.
#[rustfmt::skip]
const WITHOUT_EFFECT: &[&str] = &[
    "basic", "buffer", "clobber", "connect-timeout", "cookie-jar", "create-dirs",
    "create-file-mode", "disable", "dump-header", "etag-save", "expect100-timeout", "fail",
    "fail-early", "fail-with-body", "globoff", "happy-eyeballs-timeout-ms", "http0.9",
    "http1.0", "http1.1", "http2", "http2-prior-knowledge", "http3", "http3-only", "include",
    "ipv4", "ipv6", "keepalive", "keepalive-cnt", "keepalive-time", "libcurl", "limit-rate",
    "max-filesize", "max-redirs", "no-buffer", "no-clobber", "no-keepalive",
    "no-progress-meter", "no-sessionid", "noproxy", "out-null", "output", "output-dir", "parallel",
    "parallel-immediate", "parallel-max", "parallel-max-host", "progress-bar",
    "progress-meter", "rate", "raw", "remote-header-name", "remote-name", "remote-name-all",
    "remote-time", "remove-on-error", "retry", "retry-all-errors", "retry-connrefused",
    "retry-delay", "retry-max-time", "sessionid", "show-error", "show-headers", "silent",
    "skip-existing", "speed-limit", "speed-time", "ssl-no-revoke", "ssl-revoke-best-effort",
    "stderr", "styled-output", "suppress-connect-headers", "tcp-fastopen", "tcp-nodelay",
    "tls-max", "tlsv1", "tlsv1.0", "tlsv1.1", "tlsv1.2", "tlsv1.3", "trace", "trace-ascii",
    "trace-config", "trace-ids", "trace-time", "verbose", "write-out", "xattr",
];

/// Returns the long name of a short option.
pub fn long_name(letter: char) -> Option<&'static str> {
    let found = SHORT.iter().find(|(short, _)| *short == letter);
    found.map(|(_, name)| *name)
}

/// Returns whether the next word belongs to an option.
pub fn takes_value(name: &str) -> bool {
    WITH_VALUE.contains(&name)
}

/// Returns whether a request stays the same without the option.
pub fn is_without_effect(name: &str) -> bool {
    WITHOUT_EFFECT.contains(&name)
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    #[test]
    fn the_lists_contain_the_options_of_curl() {
        // macOS contains the program, and the command contacts no server.
        let output = Command::new("/usr/bin/curl")
            .args(["-q", "--help", "all"])
            .output()
            .unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        let mut amount = 0;
        for line in text.lines() {
            // A line is ` -o, --output <file>   Write to file instead of stdout`.
            let Some((short, rest)) = line.split_once("--") else {
                continue;
            };
            let (name, rest) = rest.split_once(' ').unwrap_or((rest, ""));
            let has_value = rest.starts_with(['<', '[']);
            assert_eq!(takes_value(name), has_value, "{line}");
            if let Some(letter) = short.trim().strip_prefix('-') {
                let letter = letter.chars().next().unwrap();
                assert_eq!(long_name(letter), Some(name), "{line}");
            }
            amount += 1;
        }
        assert!(amount > 200, "{amount}");
    }
}
