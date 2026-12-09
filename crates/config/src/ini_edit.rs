//! 설정 파일을 줄 단위로 고친다(`ps3 user add/remove`).
//!
//! 파일을 다시 직렬화하지 않고 바꿀 줄만 고친다. 주석, 섹션 순서, 빈 줄, UTF-8 BOM, 줄바꿈 형식(LF·CRLF)은 그대로 둔다.
//! 섹션과 키를 찾는 규칙은 [`IniFile`](crate::IniFile) 파서와 같다.
//!
//! - 같은 이름의 섹션이 여러 번 나오면 파서는 마지막 것만 쓰므로 키를 읽고 고칠 때도 마지막 섹션을 쓴다.
//!   섹션을 지울 때는 앞의 같은 이름 섹션이 대신 살아나지 않게 모두 지운다.
//! - 같은 섹션의 같은 키는 마지막 줄이 이긴다.
//! - `;`로 시작하는 줄만 주석이다.
//!
//! 저장은 같은 폴더의 임시 파일에 쓴 뒤 이름을 바꾼다. 원래 파일의 권한을 유지한다.

use std::io;
use std::path::{Path, PathBuf};

/// 설정 파일 편집 오류.
#[derive(Debug, thiserror::Error)]
pub enum IniEditError {
    #[error("파일을 읽을 수 없습니다: {}: {source}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("파일을 쓸 수 없습니다: {}: {source}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("UTF-8 파일만 고칠 수 있습니다: {}", .0.display())]
    Encoding(PathBuf),
}

/// 줄 단위로 고칠 수 있게 읽은 설정 파일.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IniDocument {
    lines: Vec<String>,
    bom: bool,
    newline: &'static str,
    trailing_newline: bool,
}

impl Default for IniDocument {
    fn default() -> Self {
        Self {
            lines: Vec::new(),
            bom: false,
            newline: "\n",
            trailing_newline: true,
        }
    }
}

/// 섹션 머리 줄이면 섹션 이름(파서와 같은 규칙).
fn header_name(line: &str) -> Option<&str> {
    let rest = line.trim_start().strip_prefix('[')?;
    rest.find(']').map(|end| rest[..end].trim())
}

/// 키 줄이면 trim한 키(파서와 같은 규칙: 주석 아님, 첫 `=`가 맨 앞이 아님).
fn key_name(line: &str) -> Option<&str> {
    if header_name(line).is_some() || line.trim_start().starts_with(';') {
        return None;
    }
    match line.find('=') {
        Some(index) if index > 0 => Some(line[..index].trim()),
        _ => None,
    }
}

impl IniDocument {
    /// 파일을 읽는다. 파일이 없으면 빈 문서(저장하면 새로 만든다).
    pub fn load(path: impl AsRef<Path>) -> Result<Self, IniEditError> {
        let path = path.as_ref();
        match std::fs::read(path) {
            Ok(bytes) => {
                Self::from_bytes(&bytes).ok_or_else(|| IniEditError::Encoding(path.to_path_buf()))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(IniEditError::Read {
                path: path.to_path_buf(),
                source,
            }),
        }
    }

    /// UTF-8(BOM 있거나 없음)만 받는다. UTF-16이나 잘못된 UTF-8이면 `None`.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"\xFF\xFE") || bytes.starts_with(b"\xFE\xFF") {
            return None;
        }
        let (bom, rest) = match bytes.strip_prefix(b"\xEF\xBB\xBF") {
            Some(rest) => (true, rest),
            None => (false, bytes),
        };
        let text = std::str::from_utf8(rest).ok()?;
        let mut doc = Self::parse(text);
        doc.bom = bom;
        Some(doc)
    }

    /// 문자열을 줄로 나눈다. 줄바꿈 형식은 처음 나온 줄바꿈을 따른다.
    pub fn parse(text: &str) -> Self {
        let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let trailing_newline = text.is_empty() || text.ends_with('\n');
        let mut lines: Vec<String> = text
            .split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line).to_string())
            .collect();
        if text.ends_with('\n') || text.is_empty() {
            lines.pop();
        }
        Self {
            lines,
            bom: false,
            newline,
            trailing_newline,
        }
    }

    /// 파일 내용(바이트).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut text = self.lines.join(self.newline);
        if self.trailing_newline && !self.lines.is_empty() {
            text.push_str(self.newline);
        }
        let mut bytes = Vec::with_capacity(text.len() + 3);
        if self.bom {
            bytes.extend_from_slice(b"\xEF\xBB\xBF");
        }
        bytes.extend_from_slice(text.as_bytes());
        bytes
    }

    /// 임시 파일에 쓴 뒤 이름을 바꿔 저장한다. 원래 파일이 있으면 권한을 유지한다.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), IniEditError> {
        let path = path.as_ref();
        let write_error = |source| IniEditError::Write {
            path: path.to_path_buf(),
            source,
        };
        let dir = match path.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir.to_path_buf(),
            _ => PathBuf::from("."),
        };
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let temp = dir.join(format!(".{file_name}.{}.tmp", std::process::id()));
        let result = (|| {
            std::fs::write(&temp, self.to_bytes())?;
            if let Ok(metadata) = std::fs::metadata(path) {
                std::fs::set_permissions(&temp, metadata.permissions())?;
            }
            std::fs::rename(&temp, path)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        result.map_err(write_error)
    }

    /// 이름이 `name`인 섹션 머리 줄의 위치(모두).
    fn headers(&self, name: &str) -> Vec<usize> {
        self.lines
            .iter()
            .enumerate()
            .filter(|(_, line)| header_name(line) == Some(name))
            .map(|(index, _)| index)
            .collect()
    }

    /// 섹션 본문의 끝(다음 섹션 머리 줄 또는 파일 끝, 포함하지 않음).
    fn body_end(&self, header: usize) -> usize {
        self.lines[header + 1..]
            .iter()
            .position(|line| header_name(line).is_some())
            .map_or(self.lines.len(), |offset| header + 1 + offset)
    }

    /// 섹션이 있는지.
    pub fn contains_section(&self, name: &str) -> bool {
        !self.headers(name).is_empty()
    }

    /// 섹션 `section`에 키 `key`를 `value`로 넣는다. 키가 있으면 그 줄을 바꾸고, 없으면 섹션의 마지막 키 줄 뒤에
    /// 넣는다. 섹션이 없으면 파일 끝에 빈 줄 하나를 두고 새로 만든다.
    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        let Some(&header) = self.headers(section).last() else {
            if self
                .lines
                .last()
                .is_some_and(|line| !line.trim().is_empty())
            {
                self.lines.push(String::new());
            }
            self.lines.push(format!("[{section}]"));
            self.lines.push(format!("{key} = {value}"));
            return;
        };
        let end = self.body_end(header);
        let existing = (header + 1..end)
            .rev()
            .find(|&index| key_name(&self.lines[index]) == Some(key));
        match existing {
            Some(index) => {
                let line = &self.lines[index];
                let eq = line.find('=').expect("키 줄");
                self.lines[index] = format!("{} = {value}", line[..eq].trim_end());
            }
            None => {
                // 다음 섹션 앞에 붙은 주석 뒤가 아니라 마지막 키 줄 뒤에 넣는다.
                let last_key = (header + 1..end)
                    .rev()
                    .find(|&index| key_name(&self.lines[index]).is_some())
                    .unwrap_or(header);
                self.lines.insert(last_key + 1, format!("{key} = {value}"));
            }
        }
    }

    /// 같은 이름의 섹션을 모두 지운다. 섹션 머리 줄부터 마지막 키 줄까지와 그 뒤의 빈 줄을 지우고,
    /// 다음 섹션 앞에 붙은 주석은 남긴다. 지운 섹션이 있으면 `true`.
    pub fn remove_section(&mut self, name: &str) -> bool {
        let headers = self.headers(name);
        for &header in headers.iter().rev() {
            let end = self.body_end(header);
            let mut cut = (header + 1..end)
                .rev()
                .find(|&index| key_name(&self.lines[index]).is_some())
                .map_or(header + 1, |index| index + 1);
            if end == self.lines.len() {
                cut = end;
            }
            while cut < end && self.lines[cut].trim().is_empty() {
                cut += 1;
            }
            self.lines.drain(header..cut);
            // 파일 끝 섹션을 지웠으면 앞에 남은 빈 줄도 지운다.
            if header == self.lines.len() {
                while self.lines.last().is_some_and(|line| line.trim().is_empty()) {
                    self.lines.pop();
                }
            }
        }
        !headers.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::IniFile;

    fn text(doc: &IniDocument) -> String {
        String::from_utf8(doc.to_bytes()).unwrap()
    }

    const SAMPLE: &str = "\
[Default]
# 설명
BucketName = b

[Main User]
URL = http://a
AccessKey = ak
SecretKey = sk

# Alt 설명
[Alt User]
URL=http://b
AccessKey=ak2
";

    #[test]
    fn unchanged_round_trip() {
        for input in [
            SAMPLE,
            "[a]\r\nx = 1\r\n",
            "[a]\nx = 1",
            "",
            "\u{FEFF}[a]\nx=1\n",
        ] {
            let doc = IniDocument::from_bytes(input.as_bytes()).unwrap();
            assert_eq!(text(&doc), input, "{input:?}");
        }
    }

    #[test]
    fn set_replaces_existing_key_line() {
        let mut doc = IniDocument::parse(SAMPLE);
        doc.set("Main User", "URL", "http://new");
        doc.set("Alt User", "AccessKey", "ak3");
        let out = text(&doc);
        assert!(out.contains("[Main User]\nURL = http://new\nAccessKey = ak\n"));
        assert!(out.contains("URL=http://b\nAccessKey = ak3\n"));
        assert_eq!(out.lines().count(), SAMPLE.lines().count());
    }

    #[test]
    fn set_adds_missing_key_after_last_content() {
        let mut doc = IniDocument::parse(SAMPLE);
        doc.set("Main User", "RegionName", "kr");
        let out = text(&doc);
        assert!(out.contains("SecretKey = sk\nRegionName = kr\n\n# Alt 설명\n[Alt User]"));
        assert_eq!(IniFile::parse(&out).text("Main User", "RegionName"), "kr");
    }

    #[test]
    fn set_appends_new_section() {
        let mut doc = IniDocument::parse(SAMPLE);
        doc.set("Bench User", "URL", "http://c");
        doc.set("Bench User", "AccessKey", "k");
        let out = text(&doc);
        assert!(out.ends_with("AccessKey=ak2\n\n[Bench User]\nURL = http://c\nAccessKey = k\n"));

        let mut empty = IniDocument::default();
        empty.set("A", "x", "1");
        assert_eq!(text(&empty), "[A]\nx = 1\n");
    }

    #[test]
    fn keeps_crlf_and_bom() {
        let mut doc = IniDocument::from_bytes(b"\xEF\xBB\xBF[a]\r\nx = 1\r\n").unwrap();
        doc.set("a", "y", "2");
        assert_eq!(doc.to_bytes(), b"\xEF\xBB\xBF[a]\r\nx = 1\r\ny = 2\r\n");
    }

    #[test]
    fn uses_last_duplicate_section_and_key() {
        let mut doc = IniDocument::parse("[a]\nx = 1\n[a]\nx = 2\nx = 3\n");
        doc.set("a", "x", "9");
        assert_eq!(text(&doc), "[a]\nx = 1\n[a]\nx = 2\nx = 9\n");
    }

    #[test]
    fn comments_are_not_keys() {
        let mut doc = IniDocument::parse("[a]\n;x = 1\n");
        doc.set("a", "x", "2");
        assert_eq!(text(&doc), "[a]\nx = 2\n;x = 1\n");
    }

    #[test]
    fn remove_keeps_comment_of_next_section() {
        let mut doc = IniDocument::parse(SAMPLE);
        assert!(doc.remove_section("Main User"));
        let out = text(&doc);
        assert!(
            out.contains("BucketName = b\n\n# Alt 설명\n[Alt User]"),
            "{out}"
        );
        assert!(!IniFile::parse(&out).contains_section("Main User"));
    }

    #[test]
    fn remove_last_section_trims_trailing_blank_lines() {
        let mut doc = IniDocument::parse(SAMPLE);
        assert!(doc.remove_section("Alt User"));
        assert!(text(&doc).ends_with("SecretKey = sk\n\n# Alt 설명\n"));

        let mut doc = IniDocument::parse("[a]\nx=1\n\n[b]\ny=2\n");
        doc.remove_section("b");
        assert_eq!(text(&doc), "[a]\nx=1\n");
    }

    #[test]
    fn remove_all_duplicates() {
        let mut doc = IniDocument::parse("[a]\nx=1\n[b]\ny=1\n[a]\nx=2\n");
        assert!(doc.remove_section("a"));
        assert_eq!(text(&doc), "[b]\ny=1\n");
        assert!(!doc.remove_section("a"));
    }

    #[test]
    fn rejects_non_utf8() {
        assert!(IniDocument::from_bytes(b"\xFF\xFE[\0a\0]\0").is_none());
        assert!(IniDocument::from_bytes(b"[a]\nx=\xFF\n").is_none());
    }

    #[test]
    fn save_replaces_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.ini");
        std::fs::write(&path, "[a]\nx = 1\n").unwrap();
        let mut doc = IniDocument::load(&path).unwrap();
        doc.set("a", "x", "2");
        doc.save(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[a]\nx = 2\n");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        let missing = dir.path().join("new.ini");
        let mut doc = IniDocument::load(&missing).unwrap();
        doc.set("a", "x", "1");
        doc.save(&missing).unwrap();
        assert_eq!(std::fs::read_to_string(&missing).unwrap(), "[a]\nx = 1\n");
    }
}
