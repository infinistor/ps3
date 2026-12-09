//! `ps3 user list|add|remove|check`: config.ini의 사용자(접속 정보) 섹션을 관리한다.
//!
//! 사용자는 `AccessKey` 키가 있는 섹션이다(`[Main User]`, `[Alt User]` 등). 파일은 [`IniDocument`]로 바꿀 줄만 고친다.

use std::io::{BufRead, IsTerminal, Write};

use ps3_config::{IniDocument, IniFile, IniSection, UserData};
use ps3_s3::S3Client;

/// `ps3 user` 하위 명령.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserAction {
    List,
    Add {
        name: String,
        url: Option<String>,
        access_key: Option<String>,
        secret_key: Option<String>,
        region: Option<String>,
    },
    Remove {
        name: String,
        yes: bool,
    },
    Check {
        name: String,
    },
}

const MAIN_USER: &str = "Main User";
const ALT_USER: &str = "Alt User";

/// 사용자 섹션의 키와 묻는 이름. 앞의 셋은 반드시 값이 있어야 한다.
const FIELDS: [(&str, &str); 4] = [
    ("URL", "URL"),
    ("AccessKey", "Access Key"),
    ("SecretKey", "Secret Key"),
    ("RegionName", "Region"),
];
const SECRET: usize = 2;
const REQUIRED: usize = 3;

fn is_user(section: &IniSection) -> bool {
    section.get("AccessKey").is_some()
}

/// Secret Key는 끝 4자리만 보인다.
fn mask(secret: &str) -> String {
    let chars: Vec<char> = secret.chars().collect();
    if chars.len() <= 4 {
        "*".repeat(chars.len().min(4))
    } else {
        format!(
            "****{}",
            chars[chars.len() - 4..].iter().collect::<String>()
        )
    }
}

/// 명령을 실행하고 종료 코드를 돌려준다.
pub fn run(action: UserAction, config_path: &str) -> i32 {
    let result = match action {
        UserAction::List => list(config_path),
        UserAction::Add {
            name,
            url,
            access_key,
            secret_key,
            region,
        } => add(
            config_path,
            &name,
            [url, access_key, secret_key, region],
            std::io::stdin().is_terminal(),
        ),
        UserAction::Remove { name, yes } => remove(config_path, &name, yes),
        UserAction::Check { name } => check(config_path, &name),
    };
    match result {
        Ok(()) => 0,
        Err(message) => {
            eprintln!("{message}");
            1
        }
    }
}

fn load_ini(path: &str) -> Result<IniFile, String> {
    IniFile::load(path).map_err(|e| e.to_string())
}

fn list(path: &str) -> Result<(), String> {
    let ini = load_ini(path)?;
    let rows: Vec<[String; 5]> = ini
        .iter()
        .filter(|(_, section)| is_user(section))
        .map(|(name, s)| {
            let role = match name {
                MAIN_USER => "기본",
                ALT_USER => "보조",
                _ => "",
            };
            [
                name.to_string(),
                s.text("URL").to_string(),
                s.text("RegionName").to_string(),
                s.text("AccessKey").to_string(),
                role.to_string(),
            ]
        })
        .collect();
    println!("설정 파일: {path}");
    if rows.is_empty() {
        println!("사용자가 없습니다. `ps3 user add <이름>`으로 추가합니다.");
        return Ok(());
    }
    let header = ["이름", "URL", "Region", "Access Key", "구분"];
    let width = |i: usize| {
        rows.iter()
            .map(|r| display_width(&r[i]))
            .chain([display_width(header[i])])
            .max()
            .unwrap_or(0)
    };
    let widths: Vec<usize> = (0..header.len()).map(width).collect();
    let print_row = |cells: &[&str]| {
        let line: Vec<String> = cells
            .iter()
            .zip(&widths)
            .map(|(cell, w)| format!("{cell}{}", " ".repeat(w - display_width(cell))))
            .collect();
        println!("{}", line.join("  ").trim_end());
    };
    print_row(&header);
    for row in &rows {
        print_row(&row.iter().map(String::as_str).collect::<Vec<_>>());
    }
    Ok(())
}

/// 터미널 표시 폭(한글 등 넓은 문자는 2칸).
fn display_width(text: &str) -> usize {
    text.chars()
        .map(|c| match c as u32 {
            0x1100..=0x115F
            | 0x2E80..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFF00..=0xFF60 => 2,
            _ => 1,
        })
        .sum()
}

fn validate_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() || name != name.trim() || name.contains([']', '[', '\r', '\n']) {
        return Err(format!(
            "사용자 이름으로 쓸 수 없습니다: {name:?} (빈 이름, 앞뒤 공백, [ ] 줄바꿈은 안 됩니다)"
        ));
    }
    Ok(())
}

/// 한 줄을 읽는다(줄 끝 제거). 입력이 끝났으면 오류.
fn read_line(prompt: &str, secret: bool) -> Result<String, String> {
    if secret {
        return rpassword::prompt_password(prompt)
            .map_err(|e| format!("입력을 읽을 수 없습니다: {e}"));
    }
    print!("{prompt}");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    match std::io::stdin().lock().read_line(&mut line) {
        Ok(0) => Err("입력이 끝났습니다.".to_string()),
        Ok(_) => Ok(line.trim_end_matches(['\r', '\n']).to_string()),
        Err(e) => Err(format!("입력을 읽을 수 없습니다: {e}")),
    }
}

/// `interactive`면 옵션으로 주지 않은 항목을 묻는다.
fn add(
    path: &str,
    name: &str,
    given: [Option<String>; 4],
    interactive: bool,
) -> Result<(), String> {
    validate_name(name)?;
    let ini = match IniFile::load(path) {
        Ok(ini) => ini,
        Err(ps3_config::IniError::NotFound(_)) => IniFile::default(),
        Err(e) => return Err(e.to_string()),
    };
    let existing = ini.section(name);
    if existing.is_some_and(|s| !is_user(s)) {
        return Err(format!(
            "[{name}]은(는) 사용자 섹션이 아닙니다(AccessKey가 없음). 다른 이름을 쓰세요."
        ));
    }
    let editing = existing.is_some();

    let mut values: Vec<String> = Vec::with_capacity(FIELDS.len());
    for (index, ((key, label), given)) in FIELDS.iter().zip(given).enumerate() {
        let current = existing.map(|s| s.text(key)).unwrap_or("").to_string();
        let required = index < REQUIRED;
        let value = match given {
            Some(value) => value.trim().to_string(),
            None if interactive => loop {
                let shown = if index == SECRET {
                    mask(&current)
                } else {
                    current.clone()
                };
                let prompt = if editing || !required {
                    format!("{label} [{shown}]: ")
                } else {
                    format!("{label}: ")
                };
                let input = read_line(&prompt, index == SECRET)?;
                let input = input.trim();
                let value = if input.is_empty() {
                    current.clone()
                } else {
                    input.to_string()
                };
                if required && value.is_empty() {
                    println!("{label}을(를) 입력해야 합니다.");
                    continue;
                }
                break value;
            },
            None => current.clone(),
        };
        if required && value.is_empty() {
            let option = ["--url", "--access-key", "--secret-key"][index];
            return Err(format!(
                "{label} 값이 없습니다. 터미널에서 실행하거나 {option}로 주세요."
            ));
        }
        values.push(value);
    }

    let mut doc = IniDocument::load(path).map_err(|e| e.to_string())?;
    let mut changed = Vec::new();
    for ((key, label), value) in FIELDS.iter().zip(&values) {
        let current = existing.and_then(|s| s.get(key));
        let differs = current.map(|v| v.text()) != Some(value.as_str());
        // 비어 있는 선택 항목은 새로 만들 때 쓰지 않는다.
        if differs && !(value.is_empty() && current.is_none()) {
            doc.set(name, key, value);
            changed.push(*label);
        }
    }
    if changed.is_empty() {
        println!("[{name}] 바뀐 값이 없습니다 ({path})");
        return Ok(());
    }
    doc.save(path).map_err(|e| e.to_string())?;
    if editing {
        println!("[{name}] 수정됨: {} ({path})", changed.join(", "));
    } else {
        println!("[{name}] 추가됨 ({path})");
    }
    Ok(())
}

fn remove(path: &str, name: &str, yes: bool) -> Result<(), String> {
    if name == MAIN_USER || name == ALT_USER {
        return Err(format!(
            "[{name}]은(는) 테스트가 쓰는 사용자라 지울 수 없습니다. 값을 바꾸려면 `ps3 user add \"{name}\"`을 씁니다."
        ));
    }
    let ini = load_ini(path)?;
    match ini.section(name) {
        Some(section) if is_user(section) => {}
        Some(_) => return Err(format!("[{name}]은(는) 사용자 섹션이 아닙니다.")),
        None => return Err(format!("{path}에 [{name}] 사용자가 없습니다.")),
    }
    if !yes {
        if !std::io::stdin().is_terminal() {
            return Err("터미널이 아니면 확인할 수 없습니다. 지우려면 --yes를 주세요.".to_string());
        }
        let answer = read_line(&format!("[{name}]을(를) 삭제할까요? [y/N]: "), false)?;
        if !matches!(answer.trim(), "y" | "Y" | "yes" | "YES") {
            println!("취소했습니다.");
            return Ok(());
        }
    }
    let mut doc = IniDocument::load(path).map_err(|e| e.to_string())?;
    doc.remove_section(name);
    doc.save(path).map_err(|e| e.to_string())?;
    println!("[{name}] 삭제됨 ({path})");
    Ok(())
}

fn check(path: &str, name: &str) -> Result<(), String> {
    let ini = load_ini(path)?;
    let section = ini
        .section(name)
        .filter(|s| is_user(s))
        .ok_or_else(|| format!("{path}에 [{name}] 사용자가 없습니다."))?;
    let user = UserData::new(
        section.text("URL"),
        section.text("RegionName"),
        section.text("AccessKey"),
        section.text("SecretKey"),
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let response = runtime.block_on(async {
        S3Client::from_user(&user, false, 0, false)
            .list_buckets(None, 1000, None)
            .await
    });
    match response {
        Ok(response) if response.status == 200 => {
            println!(
                "[{name}] 접속 성공: {} (버킷 {}개)",
                user.url,
                response.output.buckets().len()
            );
            Ok(())
        }
        Ok(response) => Err(format!(
            "[{name}] 접속 실패: {} (HTTP {})",
            user.url, response.status
        )),
        Err(e) => Err(format!("[{name}] 접속 실패: {} ({e})", user.url)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_secret() {
        assert_eq!(mask(""), "");
        assert_eq!(mask("abc"), "***");
        assert_eq!(mask("abcdefgh"), "****efgh");
    }

    #[test]
    fn rejects_bad_names() {
        for name in ["", " a", "a ", "a]b", "a\nb"] {
            assert!(validate_name(name).is_err(), "{name:?}");
        }
        assert!(validate_name("Bench User").is_ok());
    }

    fn temp_config(text: &str) -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.ini");
        std::fs::write(&path, text).unwrap();
        (dir, path.to_string_lossy().into_owned())
    }

    fn some(values: [&str; 4]) -> [Option<String>; 4] {
        values.map(|v| (!v.is_empty()).then(|| v.to_string()))
    }

    #[test]
    fn add_new_and_update_with_options() {
        let (_dir, path) =
            temp_config("[Main User]\nURL = http://a\nAccessKey = ak\nSecretKey = sk\n");
        add(&path, "Bench", some(["http://b", "k", "s", ""]), false).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[Main User]\nURL = http://a\nAccessKey = ak\nSecretKey = sk\n\n[Bench]\nURL = http://b\nAccessKey = k\nSecretKey = s\n"
        );
        add(&path, "Main User", some(["http://c", "", "", "kr"]), false).unwrap();
        let ini = IniFile::load(&path).unwrap();
        assert_eq!(ini.text("Main User", "URL"), "http://c");
        assert_eq!(ini.text("Main User", "AccessKey"), "ak");
        assert_eq!(ini.text("Main User", "RegionName"), "kr");
    }

    #[test]
    fn add_refuses_non_user_section() {
        let (_dir, path) = temp_config("[Default]\nBucketName = b\n");
        assert!(add(&path, "Default", some(["u", "k", "s", ""]), false).is_err());
    }

    #[test]
    fn remove_user() {
        let (_dir, path) = temp_config(
            "[Main User]\nAccessKey = a\n\n[Bench]\nAccessKey = b\n\n[Default]\nBucketName = x\n",
        );
        assert!(remove(&path, MAIN_USER, true).is_err());
        assert!(remove(&path, "Default", true).is_err());
        assert!(remove(&path, "Nope", true).is_err());
        remove(&path, "Bench", true).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[Main User]\nAccessKey = a\n\n[Default]\nBucketName = x\n"
        );
    }
}
