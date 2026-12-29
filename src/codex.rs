use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA")).join("AiUsageTray")
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Account {
    pub id: u64,
    pub alias: String,
    pub email: String,
    pub plan: String,
    pub metrics: Vec<(String, u32, Option<u64>)>,
    pub updated: u64,
    #[serde(skip)]
    pub status: &'static str,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Login,
    Read,
    Logout,
}
type Result<T> = std::result::Result<T, &'static str>;
const FAILED: &str = "No se pudo consultar Codex";
pub const RECONNECT: &str = "Reconectar";

fn parse(id: u64, profile: &Value, limits: &Value) -> Result<Account> {
    let mut a = Account {
        id,
        email: profile["email"].as_str().ok_or(RECONNECT)?.into(),
        plan: profile["planType"].as_str().unwrap_or("ChatGPT").into(),
        updated: now(),
        ..Default::default()
    };
    for (key, label) in [("primary", "Principal"), ("secondary", "Secundaria")] {
        let w = &limits[key];
        if let Some(used) = w["usedPercent"].as_f64().filter(|n| *n >= 0.0) {
            let name = match w["windowDurationMins"].as_u64() {
                Some(300) => "5 horas".into(),
                Some(10080) => "Semanal".into(),
                Some(m) => format!("{m} min"),
                None => label.into(),
            };
            a.metrics.push((
                name,
                (100.0 - used).max(0.0).round() as u32,
                w["resetsAt"].as_u64(),
            ));
        }
    }
    Ok(a)
}

fn command(id: u64) -> Result<Command> {
    let dir = home().join(format!("codex-{id}"));
    std::fs::create_dir_all(&dir).map_err(|_| "No se pudo crear el perfil")?;
    let exe = std::env::current_exe().map_err(|_| FAILED)?;
    #[cfg(test)]
    let exe = exe.parent().unwrap().with_file_name("vigia.exe");
    let mut bin = exe.with_file_name("codex.exe");
    if !bin.is_file()
        && let Some(root) = exe
            .parent()
            .and_then(|p| p.parent())
            .filter(|p| p.ends_with("target"))
            .and_then(|p| p.parent())
    {
        bin=root.join(".tools/node_modules/@openai/codex-win32-x64/vendor/x86_64-pc-windows-msvc/bin/codex.exe");
    }
    if !bin.is_file() {
        return Err("Falta codex.exe");
    }
    let mut cmd = Command::new(bin);
    cmd.current_dir(&dir)
        .env("CODEX_HOME", &dir)
        .args([
            "-c",
            "cli_auth_credentials_store=\"keyring\"",
            "-c",
            "analytics.enabled=false",
        ])
        .creation_flags(0x08000000)
        .stderr(Stdio::null())
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    Ok(cmd)
}

fn run_cli(id: u64, login: bool) -> Result<()> {
    let mut child = command(id)?
        .arg(if login { "login" } else { "logout" })
        .spawn()
        .map_err(|_| FAILED)?;
    let start = Instant::now();
    while start.elapsed().as_secs() < if login { 300 } else { 20 } {
        match child.try_wait() {
            Ok(Some(s)) => {
                return if s.success() {
                    Ok(())
                } else {
                    Err("Falló la autenticación")
                };
            }
            Ok(None) => thread::sleep(Duration::from_millis(250)),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    Err("Tiempo agotado")
}

pub fn run(id: u64, action: Action) -> Result<Option<Account>> {
    if action == Action::Logout {
        run_cli(id, false)?;
        return Ok(None);
    }
    if action == Action::Login {
        run_cli(id, true)?
    }
    let mut child = command(id)?
        .arg("app-server")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| FAILED)?;
    let mut input = child.stdin.take().unwrap();
    let out = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(out)
            .lines()
            .map_while(std::result::Result::ok)
        {
            if let Ok(v) = serde_json::from_str::<Value>(&line)
                && v.get("id").is_some()
                && tx.send(v).is_err()
            {
                break;
            }
        }
    });
    let result = (|| {
        let mut request = |n: u32, method: &str, params: Value| -> Result<Value> {
            writeln!(input, "{}", json!({"id":n,"method":method,"params":params}))
                .map_err(|_| FAILED)?;
            let reply = rx
                .recv_timeout(Duration::from_secs(20))
                .map_err(|e| match e {
                    mpsc::RecvTimeoutError::Timeout => "OpenAI: tiempo de espera agotado",
                    mpsc::RecvTimeoutError::Disconnected => FAILED,
                })?;
            if reply["id"] != n || reply.get("error").is_some() {
                return Err(FAILED);
            }
            if n == 1 {
                writeln!(input, "{{\"method\":\"initialized\"}}").map_err(|_| FAILED)?
            }
            Ok(reply)
        };
        request(
            1,
            "initialize",
            json!({"clientInfo":{"name":"ai_usage_widget","version":env!("CARGO_PKG_VERSION")}}),
        )?;
        let profile = request(2, "account/read", json!({"refreshToken":false}))?;
        let account = &profile["result"]["account"];
        if account.is_null() {
            return Err(RECONNECT);
        }
        let limits = match request(3, "account/rateLimits/read", json!(null)) {
            Ok(limits) => limits,
            Err(e) if action == Action::Login => {
                let mut a = parse(id, account, &Value::Null)?;
                a.status = e;
                return Ok(Some(a));
            }
            Err(e) => return Err(e),
        };
        parse(id, account, &limits["result"]["rateLimits"]).map(Some)
    })();
    drop(input);
    // Give Codex a chance to flush its profile and stop helpers after EOF.
    for _ in 0..40 {
        if let Ok(Some(_)) = child.try_wait() {
            return result;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requiere Codex CLI local"]
    fn empty_profile_requires_login() {
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos() as u64;
        let dir = home().join(format!("codex-{id}"));
        std::fs::create_dir_all(home()).unwrap();
        std::fs::create_dir(&dir).unwrap();
        let result = run(id, Action::Read);
        for _ in 0..20 {
            if std::fs::remove_dir_all(&dir).is_ok() {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(result.err(), Some(RECONNECT));
        assert!(!dir.exists());
    }
    #[test]
    fn limits_preserve_unknown_and_overage() {
        let a = parse(
            2,
            &json!({"email":"a@example.com"}),
            &json!({
                "primary":{"usedPercent":28,"windowDurationMins":300,"resetsAt":123},
                "secondary":{"usedPercent":112,"windowDurationMins":10080}
            }),
        )
        .unwrap();
        assert_eq!(
            a.metrics,
            vec![
                ("5 horas".into(), 72, Some(123)),
                ("Semanal".into(), 0, None)
            ]
        );
        assert!(
            parse(2, &json!({"email":"a@example.com"}), &json!({}))
                .unwrap()
                .metrics
                .is_empty()
        );
    }
}
