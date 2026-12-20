# yt-timestamps
[![Sponsor](https://img.shields.io/badge/Sponsor-KastamonuAyisi-ff69b4?logo=github&style=flat-square)](https://github.com/sponsors/KastamonuAyisi) [![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)

Extract chapter timestamps from a YouTube video description and turn them into a clean, sorted table of contents.

`yt-timestamps` is a small, **offline**, **std-only** Rust CLI (no third-party crates).
It reads a description from a file or from stdin, finds lines such as `12:34 - Chapter name`,
normalises and sorts them, and prints an ordered chapter list — as a plain table, Markdown,
JSON, CSV, or a list of ready-to-click YouTube links.

It never touches the network: even with `--url`, the URL is only used to build chapter links,
while the description text still comes from a file or stdin (for example from `yt-dlp`).

## Features

- Recognises `mm:ss` and `h:mm:ss` timestamps, with or without `-`, `|`, `:` separators,
  bullet markers (`-`, `*`, `•`, `>`), and brackets (`[12:34]`, `(12:34)`).
- Sorts chapters by time (disable with `--no-sort`).
- Removes duplicate timestamps, keeping the first title (disable with `--no-dedupe`).
- Output formats: `table` (default), `md`, `json`, `csv`, `urls`.
- `--url` accepts `youtube.com/watch?v=...`, `youtu.be/...`, `/shorts/...`, `/embed/...`,
  `/live/...`, or a bare 11-character video id, and produces clickable timestamp links.
- Reads from a file, from stdin, or from a pipe combined with `--url`.
- Clear exit codes: `0` success, `1` I/O error, `2` usage error.

## Installation

### From source with Cargo

```sh
git clone https://github.com/<your-user>/yt-timestamps.git
cd yt-timestamps
cargo install --path .
```

### Build and run locally without installing

```sh
git clone https://github.com/<your-user>/yt-timestamps.git
cd yt-timestamps
cargo build --release
./target/release/yt-timestamps metin.txt
```

Requires a stable Rust toolchain (`cargo` and `rustc`). There are no dependencies to download.

## Usage

```
yt-timestamps [OPTIONS] [FILE]

USAGE:
    yt-timestamps metin.txt
    cat metin.txt | yt-timestamps
    yt-timestamps --url https://youtube.com/watch?v=dQw4w9WgXcQ metin.txt

OPTIONS:
    -u, --url <URL>      YouTube URL or 11-character video id used to build chapter links
    -f, --format <FMT>   Output format: table (default), md, json, csv, urls
        --no-sort        Keep timestamps in the order they appear in the text
        --no-dedupe      Keep repeated timestamps (only the first is kept by default)
    -h, --help           Show help
    -V, --version        Show version
```

### Examples

Given `examples/metin.txt`:

```
Bu videoda Rust ile bir komut satiri araci yaziyoruz.

Bolumler:
0:00 Giris
1:12 - Neden Rust?
03:45 Kurulum ve ilk proje
12:34 Bolum adi
1:02:03 Uzun bolum: saatlik zaman damgasi
Ilgili linkler:
https://example.com
```

**Default table output**

```sh
$ yt-timestamps examples/metin.txt
1  00:00    Giris
2  01:12    Neden Rust?
3  03:45    Kurulum ve ilk proje
4  12:34    Bolum adi
5  1:02:03  Uzun bolum: saatlik zaman damgasi
```

**Markdown chapter list with clickable links**

```sh
$ yt-timestamps examples/metin.txt --format md --url https://youtu.be/dQw4w9WgXcQ
1. [00:00](https://youtu.be/dQw4w9WgXcQ?t=0) Giris
2. [01:12](https://youtu.be/dQw4w9WgXcQ?t=72) Neden Rust?
3. [03:45](https://youtu.be/dQw4w9WgXcQ?t=225) Kurulum ve ilk proje
4. [12:34](https://youtu.be/dQw4w9WgXcQ?t=754) Bolum adi
5. [1:02:03](https://youtu.be/dQw4w9WgXcQ?t=3723) Uzun bolum: saatlik zaman damgasi
```

**JSON and CSV for scripting**

```sh
$ yt-timestamps examples/metin.txt --format json
$ yt-timestamps examples/metin.txt --format csv > chapters.csv
```

**Timestamped links (with titles)**

```sh
$ yt-timestamps examples/metin.txt --format urls --url dQw4w9WgXcQ
https://youtu.be/dQw4w9WgXcQ?t=0 Giris
https://youtu.be/dQw4w9WgXcQ?t=72 Neden Rust?
https://youtu.be/dQw4w9WgXcQ?t=225 Kurulum ve ilk proje
https://youtu.be/dQw4w9WgXcQ?t=754 Bolum adi
https://youtu.be/dQw4w9WgXcQ?t=3723 Uzun bolum: saatlik zaman damgasi
```

**From a pipe, together with a URL**

```sh
$ yt-dlp --skip-download --get-description 'https://youtube.com/watch?v=dQw4w9WgXcQ' \
    | yt-timestamps --url 'https://youtube.com/watch?v=dQw4w9WgXcQ'
```

(`yt-dlp` is an optional external tool; `yt-timestamps` itself makes no network requests.)

**From stdin with a redirection**

```sh
$ yt-timestamps --format json < description.txt
```

## Recognised line formats

```
0:00 Intro
12:34 - Bolum adi
12:34 Bolum adi
1:02:03 | Chapter name
[00:00] Intro
(00:00) Intro
- 00:00 Intro
* 00:00 - Intro
> 00:00 Intro
```

Lines without a leading timestamp (including plain links, comments, and the usual
"Chapters:" header) are ignored.

## Tests

```sh
cargo test
```

## License

MIT — see [LICENSE](LICENSE).

This tool is **free** to use, modify, and redistribute, including for commercial work.
If it saves you time, a **voluntary** donation via
[GitHub Sponsors](https://github.com/sponsors) is very welcome but never required —
there is no paid tier, no license key, and no feature held back.