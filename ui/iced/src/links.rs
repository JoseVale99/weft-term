use regex::Regex;
use std::{ops::Range, sync::LazyLock};
use url::Url;
use weft_term::{Grid, Wide};

pub struct Link {
    pub cells: Range<usize>,
    pub url: Url,
}

pub fn visible(grid: &Grid, offset: usize) -> Vec<Link> {
    static PATTERN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)https?://[^\s<>"'`]+|(?:localhost|(?:[0-9]{1,3}\.){3}[0-9]{1,3}|\[[0-9a-f:]+\]):[0-9]+(?:[/?#][^\s<>"'`]*)?"#).expect("constant link pattern")
    });
    let mut links = Vec::new();
    let mut line = String::new();
    let mut positions = Vec::new();
    for y in 0..grid.rows() {
        let wrap = grid.view_row_wrap(y, offset);
        let row = grid.view_row(y, offset);
        if wrap == 0 && line.is_empty() && !row.iter().any(|c| c.ch == ':') {
            continue;
        }
        let count = if wrap == 0 { row.len() } else { wrap };
        for (x, c) in row.iter().take(count).enumerate() {
            if c.wide == Wide::Trailing {
                continue;
            }
            let ch = if c.attrs.hidden { ' ' } else { c.ch };
            line.push(ch);
            positions.extend(std::iter::repeat_n(y * grid.cols() + x, ch.len_utf8()));
        }
        if wrap != 0 && y + 1 < grid.rows() {
            continue;
        }
        if line.contains(':') {
            positions.push(y * grid.cols() + count);
            for m in PATTERN.find_iter(&line) {
                if line[..m.start()]
                    .ends_with(|c: char| c.is_alphanumeric() || "_/:@.-".contains(c))
                    || line[m.end()..]
                        .starts_with(|c: char| c.is_alphanumeric() || "_:-@".contains(c))
                {
                    continue;
                }
                let mut address = m.as_str().trim_end_matches(['.', ',', ';', '!']);
                for (l, r) in [('(', ')'), ('[', ']'), ('{', '}')] {
                    let extra = address
                        .matches(r)
                        .count()
                        .saturating_sub(address.matches(l).count());
                    for _ in 0..extra {
                        address = address.strip_suffix(r).unwrap_or(address);
                    }
                }
                if address.contains('\\') {
                    continue;
                }
                let parsed = if address.contains("://") {
                    Url::parse(address)
                } else {
                    Url::parse(&format!("http://{address}"))
                };
                if let Ok(url) = parsed
                    && matches!(url.scheme(), "http" | "https")
                    && url.has_host()
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.port() != Some(0)
                {
                    links.push(Link {
                        cells: positions[m.start()]..positions[m.start() + address.len()],
                        url,
                    });
                }
            }
        }
        line.clear();
        positions.clear();
    }
    links
}

mod platform {
    pub fn open(url: &url::Url) -> std::io::Result<()> {
        #[cfg(target_os = "windows")]
        let mut opener = {
            let mut c = std::process::Command::new("rundll32.exe");
            c.arg("url.dll,FileProtocolHandler");
            c
        };
        #[cfg(target_os = "macos")]
        let mut opener = std::process::Command::new("open");
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let mut opener = std::process::Command::new("xdg-open");
        if opener.arg(url.as_str()).status()?.success() {
            Ok(())
        } else {
            Err(std::io::Error::other("Browser failed to open"))
        }
    }
}
pub use platform::open;
#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::Screen;
    #[test]
    fn links_follow_cell_positions_and_soft_wraps() {
        let mut s = Screen::new();
        s.resize(14, 6);
        s.feed("界 [http://127.0.0.1:8002].\r\nlocalhost:5173".as_bytes());
        let links = visible(&s.term.grid, 0);
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].cells, 4..25);
        assert_eq!(links[0].url.as_str(), "http://127.0.0.1:8002/");
        assert_eq!(links[1].url.as_str(), "http://localhost:5173/");
    }
    #[test]
    fn reject_credentials_invalid_ports_and_unrelated_protocols() {
        let mut s = Screen::new();
        s.feed(b"file://localhost:88 https://user:pass@host:99 localhost:99999\r\nftp://127.0.0.1:90 localhost:8080abc \x1b[8mhttp://hidden");
        assert!(visible(&s.term.grid, 0).is_empty());
    }
}
