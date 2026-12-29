use super::*;
use serde_json::Value;
use std::{
    io::Read,
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub const ID: u64 = u64::MAX;
const ERROR: &str = "Antigravity: revisá la sesión de agy";

pub fn timestamp(v: &Value) -> Option<u64> {
    time::OffsetDateTime::parse(v.as_str()?, &time::format_description::well_known::Rfc3339)
        .ok()?
        .unix_timestamp()
        .try_into()
        .ok()
}

fn parse(v: &Value) -> Result<Account, &'static str> {
    let data = &v["command"]["data"];
    let mut a = Account {
        id: ID,
        email: "Google · CLI".into(),
        plan: "Antigravity CLI".into(),
        updated: now(),
        ..Default::default()
    };
    for group in data["groups"].as_array().ok_or(ERROR)? {
        let name = group["name"].as_str().unwrap_or("Modelos");
        let short = match name.to_lowercase().as_str() {
            "gemini models" => "Gemini",
            "claude and gpt models" => "Claude/GPT",
            _ => name,
        };
        for b in group["buckets"].as_array().into_iter().flatten() {
            if b["disabled"] == true {
                continue;
            }
            let Some(left) = b["remaining_fraction"]
                .as_f64()
                .filter(|f| (0.0..=1.0).contains(f))
            else {
                continue;
            };
            let window = match b["window"].as_str() {
                Some("weekly") => "7d",
                Some("5h") => "5h",
                Some(other) => other,
                None => b["name"].as_str().unwrap_or(""),
            };
            a.metrics.push((
                format!("{short} {window}"),
                (left * 100.).round() as u32,
                timestamp(&b["reset_time"]),
            ));
        }
    }
    if a.metrics.is_empty() {
        return Err("Google no informó cuotas porcentuales");
    }
    Ok(a)
}

fn agy(args: &[&str], seconds: u64) -> Result<Vec<u8>, &'static str> {
    let exe = std::env::current_exe().map_err(|_| ERROR)?;
    let mut bin = exe.with_file_name("agy.exe");
    if !bin.is_file()
        && let Some(root) = exe
            .ancestors()
            .find(|p| p.ends_with("target"))
            .and_then(|p| p.parent())
    {
        bin = root.join(".tools/agy.exe");
    }
    if !bin.is_file() {
        bin = home().with_file_name("agy/bin/agy.exe")
    }
    if !bin.is_file() {
        return Err("Instalá Antigravity CLI (agy.exe)");
    }
    let mut child = Command::new(bin)
        .args(args)
        .current_dir(home())
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| ERROR)?;
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = Vec::new();
        if stdout.take(1_048_576).read_to_end(&mut buf).is_ok() {
            let _ = tx.send(buf);
        }
    });
    let start = Instant::now();
    while start.elapsed().as_secs() < seconds {
        match child.try_wait() {
            Ok(Some(s)) if s.success() => {
                return rx.recv_timeout(Duration::from_secs(2)).map_err(|_| ERROR);
            }
            Ok(Some(status)) if args == ["login", "--status"] && status.code() == Some(1) => {
                return Err(codex::RECONNECT);
            }
            Ok(Some(_)) => return Err("Antigravity: servicio no disponible"),
            Ok(None) => thread::sleep(Duration::from_millis(150)),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    Err("Antigravity: tiempo agotado")
}

fn login_email(status: &[u8]) -> Option<&str> {
    let raw = std::str::from_utf8(status).ok()?;
    let email = raw
        .lines()
        .find_map(|l| l.trim().strip_prefix("Signed in as "))?
        .split_whitespace()
        .next()?
        .trim_matches(['<', '>', '(', ')', ',', '.']);
    let (user, domain) = email.split_once('@')?;
    (!user.is_empty()
        && domain.contains('.')
        && !domain.contains('@')
        && !email.chars().any(char::is_control))
    .then_some(email)
}

pub fn run(action: Action) -> Result<Option<Account>, &'static str> {
    // The CLI owns the Google session. Removing the widget link never logs out other tools.
    if action == Action::Logout {
        return Ok(None);
    }
    fs::create_dir_all(home()).map_err(|_| ERROR)?;
    let status = match agy(&["login", "--status"], 10) {
        Ok(status) => status,
        Err(codex::RECONNECT) if action == Action::Login => {
            agy(&["login"], 300)?;
            agy(&["login", "--status"], 10)?
        }
        Err(e) => return Err(e),
    };
    let bytes = agy(&["usage", "--json"], 30)?;
    let mut account = parse(&serde_json::from_slice(&bytes).map_err(|_| ERROR)?)?;
    if let Some(email) = login_email(&status) {
        account.email = email.into()
    }
    Ok(Some(account))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn login_identity_excludes_display_name() {
        assert_eq!(
            login_email(b"Signed in as user+work@example.com (Test User).\r\n"),
            Some("user+work@example.com")
        );
        assert_eq!(
            login_email(b"Not signed in. Contact support@example.com"),
            None
        );
    }
    #[test]
    fn separate_windows_and_skip_unknown() {
        let a=parse(&serde_json::json!({"command":{"data":{"groups":[{"name":"Gemini Models","buckets":[
            {"window":"weekly","remaining_fraction":0.7,"reset_time":"2026-01-01T00:00:00Z"},
            {"window":"5h","remaining_fraction":0.0},{"disabled":true,"remaining_fraction":0.4},{}
        ]}]}}})).unwrap();
        assert_eq!(
            a.metrics,
            vec![
                ("Gemini 7d".into(), 70, Some(1767225600)),
                ("Gemini 5h".into(), 0, None)
            ]
        );
    }
}
