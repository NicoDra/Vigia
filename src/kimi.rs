use super::*;
use serde_json::Value;
use std::{
    ptr::{null, null_mut},
    time::Duration,
};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use windows_sys::{Win32::Security::Credentials::*, core::w};

pub const ID: u64 = u64::MAX - 1;
const TARGET: *const u16 = w!("AiUsageTray/KimiCode/kimi.ai");
const VAULT: &str = "Revisá la clave de Kimi en Windows";
const INVALID: &str = "Kimi no informó cuotas compatibles";
type Result<T> = std::result::Result<T, &'static str>;

fn prompt() -> Result<String> {
    let info = CREDUI_INFOW {
        cbSize: size_of::<CREDUI_INFOW>() as u32,
        pszCaptionText: w!("Vigía · Kimi Code internacional"),
        pszMessageText: w!(
            "Usuario: dejá Kimi. En Contraseña pegá la API Key sk-kimi-… de kimi.ai/code/console. Windows la guardará tras validarla."
        ),
        ..Default::default()
    };
    let mut user = [0u16; 514];
    user[..4].copy_from_slice(&[75, 105, 109, 105]);
    let mut key = [0u16; 256];
    // SAFETY: fixed UTF-16 buffers include space for NUL; UI does not persist these values.
    let status = unsafe {
        CredUIPromptForCredentialsW(
            &info,
            TARGET,
            null(),
            0,
            user.as_mut_ptr(),
            user.len() as u32,
            key.as_mut_ptr(),
            key.len() as u32,
            &mut 0,
            CREDUI_FLAGS_GENERIC_CREDENTIALS
                | CREDUI_FLAGS_DO_NOT_PERSIST
                | CREDUI_FLAGS_ALWAYS_SHOW_UI,
        )
    };
    if status != 0 {
        return Err("Conexión de Kimi cancelada");
    }
    let value = String::from_utf16_lossy(&key)
        .trim_end_matches('\0')
        .trim()
        .to_owned();
    if !value.starts_with("sk-kimi-") {
        return Err("Se necesita una clave sk-kimi- de Kimi Code");
    }
    Ok(value)
}
fn stored() -> Result<String> {
    let mut ptr = null_mut();
    // SAFETY: copy the returned blob while Windows owns the allocation, free it exactly once.
    unsafe {
        if CredReadW(TARGET, CRED_TYPE_GENERIC, 0, &mut ptr) == 0 {
            return Err(VAULT);
        }
        let c = &*ptr;
        let bytes = if c.CredentialBlob.is_null() {
            vec![]
        } else {
            std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
        };
        CredFree(ptr.cast());
        String::from_utf8(bytes).map_err(|_| VAULT)
    }
}
fn save(key: String) -> Result<()> {
    let mut bytes = key.into_bytes();
    let c = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: TARGET.cast_mut(),
        UserName: w!("Kimi Code").cast_mut(),
        CredentialBlobSize: bytes.len() as u32,
        CredentialBlob: bytes.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // SAFETY: CredWrite copies the supplied input while bytes is alive.
    if unsafe { CredWriteW(&c, 0) } == 0 {
        return Err(VAULT);
    }
    Ok(())
}
fn num(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n| n.is_finite() && *n >= 0.)
}
fn parse(v: &Value) -> Result<Account> {
    let mut a = Account {
        id: ID,
        email: ["/email", "/user/email", "/account/email"]
            .iter()
            .find_map(|path| {
                v.pointer(path)?
                    .as_str()
                    .filter(|s| s.contains('@') && !s.contains(char::is_whitespace))
            })
            .unwrap_or("Kimi Code")
            .into(),
        plan: "kimi.ai".into(),
        updated: now(),
        ..Default::default()
    };
    let mut add = |label: &str, pool: &Value| {
        let left = if let Some(total) = num(&pool["limit"]).filter(|n| *n > 0.) {
            num(&pool["remaining"])
                .or_else(|| Some(total - num(&pool["used"])?))
                .map(|n| n / total)
        } else {
            num(&pool["used_ratio"])
                .filter(|n| *n <= 1.)
                .map(|n| 1. - n)
        };
        if let Some(f) = left {
            a.metrics.push((
                label.to_owned(),
                (f.clamp(0., 1.) * 100.).round() as u32,
                google::timestamp(&pool["reset_time"])
                    .or_else(|| google::timestamp(&pool["resetTime"])),
            ));
        }
    };
    let five = v["limits"].as_array().and_then(|l| {
        l.iter().find(|item| {
            let w = &item["window"];
            num(&w["duration"]) == Some(300.) && w["timeUnit"] == "TIME_UNIT_MINUTE"
        })
    });
    if let Some(w) = five.filter(|w| num(&w["detail"]["limit"]).is_some_and(|n| n > 0.)) {
        add("5 horas", &w["detail"])
    } else {
        add("5 horas", &v["usages"]["limit_5h"])
    }
    add("Mensual", &v["usages"]["limit_month_total"]);
    add("Código", &v["usages"]["limit_month_code"]);
    if v["usages"].is_null() {
        add("Total", &v["usage"])
    }
    if a.metrics.is_empty() {
        return Err(INVALID);
    }
    Ok(a)
}

pub fn run(action: Action) -> Result<Option<Account>> {
    if action == Action::Logout {
        // SAFETY: target is a constant NUL-terminated name scoped to this widget.
        if unsafe { CredDeleteW(TARGET, CRED_TYPE_GENERIC, 0) } == 0
            && std::io::Error::last_os_error().raw_os_error() != Some(1168)
        {
            return Err(VAULT);
        }
        return Ok(None);
    }
    let key = if action == Action::Login {
        prompt()?
    } else {
        stored()?
    };
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .max_redirects(0)
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .new_agent();
    let mut res = agent
        .get("https://api.kimi.ai/coding/v1/usages")
        .header("User-Agent", concat!("Vigia/", env!("CARGO_PKG_VERSION")))
        .header("Authorization", format!("Bearer {key}"))
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(401 | 403) => "Kimi rechazó la clave o el acceso",
            ureq::Error::StatusCode(429) => "Kimi: demasiadas consultas",
            ureq::Error::StatusCode(500..=599) => "Kimi: servicio temporalmente no disponible",
            ureq::Error::Timeout(_) => "Kimi: tiempo de espera agotado",
            _ => "No se pudo consultar Kimi",
        })?;
    let a = parse(&res.body_mut().read_json().map_err(|_| INVALID)?)?;
    if action == Action::Login {
        save(key)?
    }
    Ok(Some(a))
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn mixed_windows() {
        let a=parse(&json!({"limits":[{"window":{"duration":300,"timeUnit":"TIME_UNIT_MINUTE"},"detail":{"limit":"80","remaining":"12"}}],"usages":{"limit_month_total":{"used_ratio":0.37}}})).unwrap();
        assert_eq!(
            a.metrics,
            vec![("5 horas".into(), 15, None), ("Mensual".into(), 63, None)]
        );
        assert!(parse(&json!({"usage":{"limit":0,"remaining":0}})).is_err());
    }
}
