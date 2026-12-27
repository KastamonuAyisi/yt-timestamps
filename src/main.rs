//! yt-timestamps: extract chapter timestamps from a YouTube description.
//!
//! Offline, standard-library-only tool. It never touches the network: the
//! description text comes from a local file, stdin, or a pipe.

use std::env;
use std::fs;
use std::io::{self, IsTerminal, Read};
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const PROG: &str = "yt-timestamps";

const HELP: &str = "\
yt-timestamps - extract chapter timestamps from a YouTube description

USAGE:
    yt-timestamps [OPTIONS] [FILE]
    yt-timestamps --url <URL> [OPTIONS] [FILE]
    cat description.txt | yt-timestamps

ARGS:
    <FILE>    Description text file. Use '-' to read from stdin.
              When omitted, text is read from stdin.

OPTIONS:
    --url <URL>        YouTube URL (watch, youtu.be, shorts, embed, live) or a
                       bare 11-character video id. The video id is used to build
                       clickable chapter links. No network request is made: the
                       description is still read from FILE or stdin.
    -f, --format <FMT> Output format: table (default), md, json, csv, urls
        --no-sort      Keep timestamps in the order they appear in the text
        --no-dedupe    Keep repeated timestamps (only the first is kept by default)
    -h, --help         Show this help
    -V, --version      Show version

EXAMPLES:
    yt-timestamps metin.txt
    yt-timestamps metin.txt --format md --url https://youtu.be/dQw4w9WgXcQ
    yt-dlp --skip-download --get-description <URL> | yt-timestamps --url <URL>
    yt-timestamps -f json < metin.txt

NOTES:
    Recognised lines (after optional bullet markers such as '-', '*', '>' and
    optional brackets like '[12:34]' or '(12:34)'):

        12:34 - Bolum adi
        12:34 Bolum adi
        1:02:03 | Chapter name
        [00:00] Intro
";

/// A single parsed chapter entry.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Chapter {
    /// Start position in seconds.
    secs: u64,
    /// Title text (never empty).
    title: String,
}

impl Chapter {
    /// Timestamp in H:MM:SS when at least one hour long, otherwise MM:SS.
    fn timestamp(&self) -> String {
        format_timestamp(self.secs)
    }

    /// Link to the chapter, if a video id is known.
    fn link(&self, video_id: Option<&str>) -> Option<String> {
        video_id.map(|id| format!("https://youtu.be/{}?t={}", id, self.secs))
    }
}

fn format_timestamp(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{}:{:02}:{:02}", h, m, s)
    } else {
        format!("{:02}:{:02}", m, s)
    }
}

/// Parse a timestamp token like `12:34` or `1:02:03` into seconds.
fn parse_timestamp(token: &str) -> Option<u64> {
    let parts: Vec<&str> = token.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    for p in &parts {
        if p.is_empty() || p.len() > 6 || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
    }
    let nums: Vec<u64> = parts
        .iter()
        .map(|p| p.parse::<u64>())
        .collect::<Result<_, _>>()
        .ok()?;
    let secs = match nums.as_slice() {
        [m, s] => {
            if *s >= 60 {
                return None;
            }
            m * 60 + s
        }
        [h, m, s] => {
            if *m >= 60 || *s >= 60 {
                return None;
            }
            h * 3600 + m * 60 + s
        }
        _ => return None,
    };
    Some(secs)
}

/// Strip leading bullet / quote markers from a line.
fn strip_bullets(mut line: &str) -> &str {
    loop {
        let trimmed = line.trim_start();
        let first = match trimmed.chars().next() {
            Some(c) => c,
            None => return "",
        };
        // A leading run of digits is not a bullet, stop before eating it.
        if first.is_ascii_digit() {
            return trimmed;
        }
        // Leading "-", "*", "•", ">" markers are bullets only when followed by
        // whitespace or a bracket; "-12:34" is not a valid line anyway.
        let rest = &trimmed[first.len_utf8()..];
        let is_bullet = matches!(first, '-' | '*' | '•' | '·' | '>' | '–' | '—')
            && (rest.starts_with(char::is_whitespace)
                || rest.starts_with('[')
                || rest.starts_with('('));
        if is_bullet {
            line = rest;
            continue;
        }
        // Anything else stops here.
        return trimmed;
    }
}

/// Parse one line of description text into a chapter, if it looks like one.
fn parse_line(raw: &str) -> Option<Chapter> {
    let line = strip_bullets(raw).trim_matches(|c: char| c == ' ' || c == '\t');
    if line.is_empty() {
        return None;
    }
    let (mut rest, closing) = match line.chars().next()? {
        '[' => (&line[1..], Some(']')),
        '(' => (&line[1..], Some(')')),
        _ => (line, None),
    };

    // Timestamp: digits and colons only.
    let ts_len = rest
        .find(|c: char| !(c.is_ascii_digit() || c == ':'))
        .unwrap_or(rest.len());
    if ts_len == 0 || ts_len == rest.len() {
        // Needs a separator and a title after the timestamp.
        return None;
    }
    let token = &rest[..ts_len];
    rest = &rest[ts_len..];

    if let Some(close) = closing {
        if rest.starts_with(close) {
            rest = &rest[close.len_utf8()..];
            // A wrapped timestamp must be followed by a title, not another token.
        } else {
            return None;
        }
    }

    // Separator between timestamp and title: spaces and dashes/pipes/colons/dots.
    let trimmed = rest.trim_start();
    if !rest.starts_with(char::is_whitespace) && !rest.starts_with('-') {
        return None;
    }
    let title = trimmed
        .trim_start_matches(|c: char| {
            matches!(c, '-' | '–' | '—' | ':' | '|' | '.' | '·') || c.is_whitespace()
        })
        .trim_end();
    if title.is_empty() {
        return None;
    }

    let secs = parse_timestamp(token)?;
    Some(Chapter {
        secs,
        title: title.to_string(),
    })
}

/// Extract all chapters from a description text.
fn parse_text(text: &str) -> Vec<Chapter> {
    text.lines().filter_map(parse_line).collect()
}

/// Sort by start time (stable) and drop repeated timestamps unless disabled.
fn organize(chapters: Vec<Chapter>, sort: bool, dedupe: bool) -> Vec<Chapter> {
    let mut out = chapters;
    if sort {
        out.sort_by_key(|c| c.secs);
    }
    if dedupe {
        let mut seen = std::collections::HashSet::new();
        out.retain(|c| seen.insert(c.secs));
    }
    out
}

/// Extract the 11-character video id from a YouTube URL or bare id.
fn extract_video_id(input: &str) -> Option<String> {
    let s = input.trim();
    let is_valid = |cand: &str| {
        cand.len() == 11
            && cand
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    if is_valid(s) {
        return Some(s.to_string());
    }
    // Drop scheme, then host, then path/query.
    let after_scheme = s.split("://").nth(1).unwrap_or(s);
    let (host, path) = match after_scheme.find('/') {
        Some(idx) => (&after_scheme[..idx], &after_scheme[idx + 1..]),
        None => (after_scheme, ""),
    };
    let host = host.split('@').next_back().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host).to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host).to_string();

    let (path_only, query) = match path.find('?') {
        Some(idx) => (&path[..idx], &path[idx + 1..]),
        None => (path, ""),
    };

    if host == "youtu.be" {
        let id = path_only.split('/').next().unwrap_or("");
        return is_valid(id).then(|| id.to_string());
    }

    if host == "youtube.com" || host.ends_with(".youtube.com") || host == "youtube-nocookie.com" {
        if path_only.starts_with("watch") {
            for pair in query.split('&') {
                if let Some(v) = pair.strip_prefix("v=") {
                    let id = v.split('&').next().unwrap_or(v);
                    if is_valid(id) {
                        return Some(id.to_string());
                    }
                }
            }
        }
        for prefix in ["shorts/", "embed/", "live/", "v/"] {
            if let Some(rest) = path_only.strip_prefix(prefix) {
                let id = rest.split(['/', '?', '&']).next().unwrap_or("");
                if is_valid(id) {
                    return Some(id.to_string());
                }
            }
        }
    }
    None
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Table,
    Markdown,
    Json,
    Csv,
    Urls,
}

fn render(chapters: &[Chapter], format: Format, video_id: Option<&str>) -> String {
    if chapters.is_empty() {
        return match format {
            Format::Json => "[]".to_string(),
            Format::Csv => "start,timestamp,seconds,title\n".to_string(),
            _ => String::new(),
        };
    }
    let ts: Vec<String> = chapters.iter().map(|c| c.timestamp()).collect();
    let width = ts.iter().map(|t| t.len()).max().unwrap_or(0);
    let idx_width = chapters.len().to_string().len();
    let mut out = String::new();

    match format {
        Format::Table => {
            for (i, c) in chapters.iter().enumerate() {
                out.push_str(&format!(
                    "{:>iw$}  {:<tw$}  {}\n",
                    i + 1,
                    ts[i],
                    c.title,
                    iw = idx_width,
                    tw = width
                ));
            }
        }
        Format::Markdown => {
            for (i, c) in chapters.iter().enumerate() {
                match c.link(video_id) {
                    Some(link) => {
                        out.push_str(&format!("{}. [{}]({}) {}\n", i + 1, ts[i], link, c.title))
                    }
                    None => out.push_str(&format!("{}. `{}` {}\n", i + 1, ts[i], c.title)),
                }
            }
        }
        Format::Json => {
            out.push_str("[\n");
            for (i, c) in chapters.iter().enumerate() {
                let comma = if i + 1 == chapters.len() { "" } else { "," };
                let link = match c.link(video_id) {
                    Some(l) => format!(",\"url\":\"{}\"", json_escape(&l)),
                    None => String::new(),
                };
                out.push_str(&format!(
                    "  {{\"index\":{},\"timestamp\":\"{}\",\"seconds\":{},\"title\":\"{}\"{}}}{}\n",
                    i + 1,
                    ts[i],
                    c.secs,
                    json_escape(&c.title),
                    link,
                    comma
                ));
            }
            out.push_str("]\n");
        }
        Format::Csv => {
            out.push_str("start,timestamp,seconds,title\n");
            for (i, c) in chapters.iter().enumerate() {
                out.push_str(&format!(
                    "{},{},{},{}\n",
                    i + 1,
                    ts[i],
                    c.secs,
                    csv_field(&c.title)
                ));
            }
        }
        Format::Urls => match video_id {
            Some(id) => {
                for c in chapters.iter() {
                    out.push_str(&format!(
                        "{} {}\n",
                        c.link(Some(id)).unwrap_or_default(),
                        c.title
                    ));
                }
            }
            None => {
                for (i, c) in chapters.iter().enumerate() {
                    out.push_str(&format!("{}  {}\n", ts[i], c.title));
                }
            }
        },
    }
    out
}

struct Options {
    input: Option<String>,
    url: Option<String>,
    format: Format,
    sort: bool,
    dedupe: bool,
}

enum Command {
    Run(Options),
    Help,
    Version,
}

fn parse_args(args: &[String]) -> Result<Command, String> {
    let mut opts = Options {
        input: None,
        url: None,
        format: Format::Table,
        sort: true,
        dedupe: true,
    };
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        // Support both "--flag value" and "--flag=value".
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v.to_string())),
            _ => (arg, None),
        };
        if inline.is_some()
            && matches!(
                name,
                "--help" | "--version" | "--no-sort" | "--sort" | "--no-dedupe" | "--dedupe"
            )
        {
            return Err(format!("{}: '{}' does not take a value", PROG, name));
        }
        let take_value = |i: &mut usize, flag: &str| -> Result<String, String> {
            if let Some(v) = inline.clone() {
                return Ok(v);
            }
            *i += 1;
            args.get(*i)
                .cloned()
                .ok_or_else(|| format!("{}: '{}' requires a value", PROG, flag))
        };
        match name {
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "--url" | "-u" => opts.url = Some(take_value(&mut i, "--url")?),
            "-f" | "--format" => {
                let v = take_value(&mut i, "--format")?;
                opts.format = match v.to_ascii_lowercase().as_str() {
                    "table" | "txt" | "text" => Format::Table,
                    "md" | "markdown" => Format::Markdown,
                    "json" => Format::Json,
                    "csv" => Format::Csv,
                    "urls" | "links" => Format::Urls,
                    other => {
                        return Err(format!(
                            "{}: unknown format '{}' (try table, md, json, csv, urls)",
                            PROG, other
                        ))
                    }
                };
            }
            "--no-sort" => opts.sort = false,
            "--sort" => opts.sort = true,
            "--no-dedupe" => opts.dedupe = false,
            "--dedupe" => opts.dedupe = true,
            "-" => {
                if opts.input.is_some() {
                    return Err(format!("{}: more than one input given", PROG));
                }
                opts.input = Some("-".to_string());
            }
            other if other.starts_with('-') && other.len() > 1 => {
                return Err(format!("{}: unknown option '{}'", PROG, other));
            }
            other => {
                if opts.input.is_some() {
                    return Err(format!("{}: more than one input given", PROG));
                }
                opts.input = Some(other.to_string());
            }
        }
        i += 1;
    }
    Ok(Command::Run(opts))
}

fn read_input(input: &Option<String>) -> Result<String, String> {
    match input.as_deref() {
        None | Some("-") => {
            let mut buf = String::new();
            io::stdin()
                .read_to_string(&mut buf)
                .map_err(|e| format!("{}: cannot read stdin: {}", PROG, e))?;
            Ok(buf)
        }
        Some(path) => {
            fs::read_to_string(path).map_err(|e| format!("{}: cannot read '{}': {}", PROG, path, e))
        }
    }
}

fn run(args: &[String]) -> Result<String, (String, u8)> {
    let cmd = parse_args(args).map_err(|e| (e, 2))?;
    let opts = match cmd {
        Command::Help => return Ok(HELP.to_string()),
        Command::Version => return Ok(format!("{} {}\n", PROG, VERSION)),
        Command::Run(o) => o,
    };

    let video_id = match opts.url.as_deref() {
        Some(u) => Some(extract_video_id(u).ok_or_else(|| {
            (
                format!(
                    "{}: could not find a video id in '{}' (expected a YouTube URL or an 11-character id)",
                    PROG, u
                ),
                2u8,
            )
        })?),
        None => None,
    };

    // Offline only: the description must come from a file or a pipe.
    if opts.input.is_none() && io::stdin().is_terminal() {
        return Err((
            format!(
                "{prog}: no description text given.\n\
                 Pass a file, pipe the description on stdin, or both:\n\
                 \x20 {prog} metin.txt\n\
                 \x20 yt-dlp --skip-download --get-description <URL> | {prog} --url <URL>\n\
                 ({prog} never accesses the network itself.)",
                prog = PROG
            ),
            2,
        ));
    }

    let text = read_input(&opts.input).map_err(|e| (e, 1))?;
    let chapters = organize(parse_text(&text), opts.sort, opts.dedupe);
    if chapters.is_empty() {
        eprintln!(
            "{}: no chapter timestamps found (expected lines like '12:34 - Chapter title')",
            PROG
        );
    }
    Ok(render(&chapters, opts.format, video_id.as_deref()))
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok(out) => {
            print!("{}", out);
            ExitCode::SUCCESS
        }
        Err((msg, code)) => {
            eprintln!("{}", msg);
            ExitCode::from(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_sorts_common_lines() {
        let text = "\
Kanal tanitimi
12:34 - Bolum adi
0:00 - Intro
5:07 Kurulum
bizi takip edin
3:21 | Ipuclari
";
        let got = organize(parse_text(text), true, true);
        let secs: Vec<u64> = got.iter().map(|c| c.secs).collect();
        assert_eq!(secs, vec![0, 201, 307, 754]);
        assert_eq!(got[0].title, "Intro");
        assert_eq!(got[1].title, "Ipuclari");
        assert_eq!(got[2].title, "Kurulum");
        assert_eq!(got[3].title, "Bolum adi");
    }

    #[test]
    fn parses_hours_and_formats_timestamps() {
        let c = parse_line("1:02:03 - Uzun bolum").expect("should parse");
        assert_eq!(c.secs, 3723);
        assert_eq!(c.timestamp(), "1:02:03");
        assert_eq!(format_timestamp(0), "00:00");
        assert_eq!(format_timestamp(754), "12:34");
        assert_eq!(format_timestamp(3600), "1:00:00");
    }

    #[test]
    fn handles_bullets_and_brackets() {
        let got = parse_text("- 0:00 Intro\n* [2:10] Setup\n> (3:45) Kapanis\n• 10:00 - Ekstra\n");
        let titles: Vec<&str> = got.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, vec!["Intro", "Setup", "Kapanis", "Ekstra"]);
        assert_eq!(got[1].secs, 130);
        assert_eq!(got[2].secs, 225);
    }

    #[test]
    fn rejects_non_chapter_lines() {
        let bad = [
            "12:60 - saniye gecersiz",
            "1:75:00 - dakika gecersiz",
            "12:34",
            "12:34 -   ",
            "abc 12:34 - ortada",
            "bolum 12:34",
            "https://example.com/12:34",
            "",
        ];
        for line in bad {
            assert!(parse_line(line).is_none(), "should not parse: {:?}", line);
        }
    }

    #[test]
    fn dedupes_and_no_sort() {
        let text = "5:00 - B\n1:00 - A\n5:00 - B tekrar\n";
        let sorted = organize(parse_text(text), true, true);
        assert_eq!(sorted.len(), 2);
        assert_eq!(sorted[0].title, "A");
        assert_eq!(sorted[1].title, "B");

        let unsorted = organize(parse_text(text), false, false);
        let titles: Vec<&str> = unsorted.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, vec!["B", "A", "B tekrar"]);
    }

    #[test]
    fn extracts_video_ids() {
        let cases = [
            (
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
                Some("dQw4w9WgXcQ"),
            ),
            (
                "https://youtube.com/watch?v=dQw4w9WgXcQ&t=42s",
                Some("dQw4w9WgXcQ"),
            ),
            ("https://youtu.be/dQw4w9WgXcQ", Some("dQw4w9WgXcQ")),
            ("https://youtu.be/dQw4w9WgXcQ?t=10", Some("dQw4w9WgXcQ")),
            (
                "https://www.youtube.com/shorts/dQw4w9WgXcQ",
                Some("dQw4w9WgXcQ"),
            ),
            (
                "https://www.youtube.com/live/dQw4w9WgXcQ?feature=share",
                Some("dQw4w9WgXcQ"),
            ),
            (
                "https://www.youtube.com/embed/dQw4w9WgXcQ",
                Some("dQw4w9WgXcQ"),
            ),
            ("dQw4w9WgXcQ", Some("dQw4w9WgXcQ")),
            ("https://example.com/watch?v=dQw4w9WgXcQ", None),
            ("https://youtu.be/short", None),
        ];
        for (input, expected) in cases {
            assert_eq!(
                extract_video_id(input).as_deref(),
                expected,
                "input: {}",
                input
            );
        }
    }

    #[test]
    fn renders_all_formats() {
        let chapters = organize(parse_text("0:00 - Intro\n2:10 - \"Setup\"\n"), true, true);
        let table = render(&chapters, Format::Table, None);
        assert!(table.contains("1  00:00  Intro"), "table: {}", table);
        assert!(table.contains("2  02:10  \"Setup\""), "table: {}", table);

        let md = render(&chapters, Format::Markdown, Some("dQw4w9WgXcQ"));
        assert!(
            md.contains("1. [00:00](https://youtu.be/dQw4w9WgXcQ?t=0) Intro"),
            "md: {}",
            md
        );

        let json = render(&chapters, Format::Json, Some("dQw4w9WgXcQ"));
        assert!(
            json.contains("\"title\":\"\\\"Setup\\\"\""),
            "json: {}",
            json
        );
        assert!(json.contains("\"seconds\":130"), "json: {}", json);
        assert!(json.trim_end().ends_with(']'), "json: {}", json);

        let csv = render(&chapters, Format::Csv, None);
        assert!(
            csv.starts_with("start,timestamp,seconds,title\n"),
            "csv: {}",
            csv
        );
        assert!(
            csv.contains("2,02:10,130,\"\"\"Setup\"\"\""),
            "csv: {}",
            csv
        );

        let urls = render(&chapters, Format::Urls, Some("dQw4w9WgXcQ"));
        assert!(
            urls.contains("https://youtu.be/dQw4w9WgXcQ?t=130 \"Setup\""),
            "urls: {}",
            urls
        );
    }

    #[test]
    fn parses_cli_flags() {
        let args: Vec<String> = [
            "metin.txt",
            "--format=json",
            "--no-sort",
            "--url",
            "https://youtu.be/dQw4w9WgXcQ",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        match parse_args(&args).expect("args should parse") {
            Command::Run(o) => {
                assert_eq!(o.input.as_deref(), Some("metin.txt"));
                assert_eq!(o.format, Format::Json);
                assert!(!o.sort);
                assert_eq!(o.url.as_deref(), Some("https://youtu.be/dQw4w9WgXcQ"));
            }
            _ => panic!("expected Run"),
        }
        assert!(parse_args(&["--format".to_string(), "xml".to_string()]).is_err());
        assert!(parse_args(&["--bogus".to_string()]).is_err());
        assert!(matches!(
            parse_args(&["--help".to_string()]),
            Ok(Command::Help)
        ));
    }

    #[test]
    fn rejects_inline_values_for_valueless_flags() {
        for flag in [
            "--no-sort",
            "--sort",
            "--no-dedupe",
            "--dedupe",
            "--help",
            "--version",
        ] {
            for value in ["false", "0", "true", "unexpected", ""] {
                let arg = format!("{flag}={value}");
                let error = match parse_args(&[arg.clone()]) {
                    Err(error) => error,
                    Ok(_) => panic!("accepted invalid valueless option: {arg}"),
                };
                assert!(error.contains("does not take a value"), "{arg}: {error}");
            }
        }
    }

    #[test]
    fn preserves_bare_flags_and_inline_value_options() {
        for arg in ["--help", "-h"] {
            assert!(matches!(parse_args(&[arg.to_string()]), Ok(Command::Help)));
        }
        for arg in ["--version", "-V"] {
            assert!(matches!(
                parse_args(&[arg.to_string()]),
                Ok(Command::Version)
            ));
        }

        let args = [
            "--no-sort",
            "--no-dedupe",
            "--format=json",
            "--url=https://www.youtube.com/watch?v=AbCdEfG_1-2",
            "description=notes.txt",
        ]
        .map(str::to_string);
        let Ok(Command::Run(opts)) = parse_args(&args) else {
            panic!("expected Run");
        };
        assert!(!opts.sort);
        assert!(!opts.dedupe);
        assert_eq!(opts.format, Format::Json);
        assert_eq!(
            opts.url.as_deref(),
            Some("https://www.youtube.com/watch?v=AbCdEfG_1-2")
        );
        assert_eq!(opts.input.as_deref(), Some("description=notes.txt"));

        let args = ["--no-sort", "--sort", "--no-dedupe", "--dedupe", "-"].map(str::to_string);
        let Ok(Command::Run(opts)) = parse_args(&args) else {
            panic!("expected Run");
        };
        assert!(opts.sort);
        assert!(opts.dedupe);
        assert_eq!(opts.input.as_deref(), Some("-"));
    }

    #[test]
    fn run_with_file_and_url() {
        let dir = std::env::temp_dir().join("yt-timestamps-test");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("desc.txt");
        fs::write(&path, "3:00 - Ikinci\n0:00 - Birinci\n").unwrap();
        let args: Vec<String> = vec![
            path.to_string_lossy().to_string(),
            "--format".to_string(),
            "md".to_string(),
            "--url".to_string(),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
        ];
        let out = run(&args).expect("should run");
        assert!(
            out.contains("1. [00:00](https://youtu.be/dQw4w9WgXcQ?t=0) Birinci"),
            "{}",
            out
        );
        assert!(
            out.contains("2. [03:00](https://youtu.be/dQw4w9WgXcQ?t=180) Ikinci"),
            "{}",
            out
        );
    }
}
