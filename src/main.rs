#![windows_subsystem = "windows"]

mod codex;
mod google;
mod kimi;
mod network;
mod ui;
use codex::{Account, Action, home, now};
use serde::{Deserialize, Serialize};
use std::{fs, sync::mpsc, thread};

const PROVIDERS: [(&str, &str); 4] = [
    ("OpenAI", "https://chatgpt.com/codex/settings/usage"),
    ("Claude", "https://claude.ai/settings/usage"),
    ("Kimi AI", "https://www.kimi.ai/code/console"),
    ("Antigravity", "https://antigravity.google/"),
];

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    theme: Theme,
    google: Option<Account>,
    kimi: Option<Account>,
    accounts: Vec<Account>,
    selected: u64,
    private: bool,
    expanded: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Account {
    fn label(&self, private: bool, number: usize) -> String {
        if !self.alias.is_empty() && !self.alias.contains('@') {
            self.alias.clone()
        } else if private && self.email.contains('@') {
            format!("Cuenta {number}")
        } else {
            self.email.clone()
        }
    }
}

impl Settings {
    fn account_mut(&mut self, id: u64) -> Option<&mut Account> {
        match id {
            google::ID => self.google.as_mut(),
            kimi::ID => self.kimi.as_mut(),
            _ => self.accounts.iter_mut().find(|a| a.id == id),
        }
    }
}

type Reply = (u64, Action, Result<Option<Account>, &'static str>);
struct Notice {
    provider: &'static str,
    success: bool,
    detail: &'static str,
}
impl Notice {
    fn from_reply(
        id: u64,
        action: Action,
        result: &Result<Option<Account>, &'static str>,
    ) -> Option<Self> {
        if action == Action::Read {
            return None;
        }
        let provider = match id {
            google::ID => "Antigravity",
            kimi::ID => "Kimi Code",
            _ => "OpenAI",
        };
        let (success, detail) = match result {
            Err(e) => (false, *e),
            Ok(None) => (true, "Cuenta desvinculada"),
            Ok(Some(a)) if !a.status.is_empty() || a.metrics.is_empty() => {
                (false, "Sesión iniciada, sin datos de cuota")
            }
            Ok(Some(_)) => (true, "Conexión exitosa"),
        };
        Some(Self {
            provider,
            success,
            detail,
        })
    }
}
#[derive(Default)]
struct State {
    offline: bool,
    refresh_pending: bool,
    data: Settings,
    demo: bool,
    busy: Option<mpsc::Receiver<Reply>>,
    message: &'static str,
    scroll: i32,
}

impl State {
    fn load() -> Self {
        let data = fs::read(home().join("settings.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            data,
            offline: network::offline(),
            ..Default::default()
        }
    }
    fn save(&mut self) {
        let tmp = home().join("settings.tmp");
        if fs::create_dir_all(home())
            .and_then(|_| fs::write(&tmp, serde_json::to_vec(&self.data)?))
            .and_then(|_| fs::rename(tmp, home().join("settings.json")))
            .is_err()
        {
            self.message = "No se pudo guardar la configuración";
        }
    }
    fn connectivity(&mut self, offline: bool) -> bool {
        if self.offline == offline {
            return false;
        }
        self.offline = offline;
        self.refresh_pending = !offline;
        if self.message == network::OFFLINE {
            self.message = ""
        }
        true
    }
    fn start(&mut self, action: Action, id: u64) {
        if self.demo || self.busy.is_some() {
            return;
        }
        if self.offline && action != Action::Logout {
            if action == Action::Login {
                self.message = network::OFFLINE
            }
            return;
        }
        if action == Action::Read {
            self.refresh_pending = false;
        }
        let ids: Vec<_> = if action == Action::Read {
            self.data
                .accounts
                .iter()
                .filter(|a| a.status != codex::RECONNECT)
                .map(|a| a.id)
                .chain(self.data.google.iter().map(|_| google::ID))
                .chain(self.data.kimi.iter().map(|_| kimi::ID))
                .collect()
        } else {
            vec![id]
        };
        if ids.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.busy = Some(rx);
        self.message = match action {
            Action::Login if id == kimi::ID => "Validando clave de Kimi Code…",
            Action::Login => "Completá el inicio en el navegador…",
            Action::Read => "Actualizando…",
            Action::Logout => "Desconectando…",
        };
        thread::spawn(move || {
            for id in ids {
                if action == Action::Read && network::offline() {
                    break;
                }
                let result = match id {
                    google::ID => google::run(action),
                    kimi::ID => kimi::run(action),
                    _ => codex::run(id, action),
                };
                if tx.send((id, action, result)).is_err() {
                    break;
                }
            }
        });
    }
    fn receive(&mut self) -> Option<Notice> {
        let mut notice = None;
        while let Some(rx) = &self.busy {
            match rx.try_recv() {
                Ok((id, action, result)) => {
                    if action == Action::Read && (self.offline || self.refresh_pending) {
                        continue;
                    }
                    if action == Action::Login && self.offline && result.is_err() {
                        self.message = network::OFFLINE;
                        continue;
                    }
                    notice = Notice::from_reply(id, action, &result);
                    self.apply(id, action, result);
                    self.save();
                    if let Some(n) = &mut notice {
                        if self.message == "No se pudo guardar la configuración" {
                            n.success = false;
                            n.detail = self.message;
                        }
                        self.message = "";
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => {
                    self.busy = None;
                    if self.message.ends_with('…') {
                        self.message = ""
                    }
                }
            }
        }
        notice
    }
    fn apply(
        &mut self,
        id: u64,
        action: Action,
        mut result: Result<Option<Account>, &'static str>,
    ) {
        let d = &mut self.data;
        // Don't carry a label across a Google account switch or a replacement API key.
        if let Ok(Some(next)) = &mut result
            && let Some(prev) = d.account_mut(id)
            && prev.email.eq_ignore_ascii_case(&next.email)
            && !(id == kimi::ID && action == Action::Login)
        {
            next.alias = prev.alias.clone();
        }
        if matches!(id, google::ID | kimi::ID) {
            let slot = if id == google::ID {
                &mut d.google
            } else {
                &mut d.kimi
            };
            match result {
                Ok(account) => *slot = account,
                Err(e) => {
                    self.message = e;
                    if let Some(a) = slot {
                        a.status = e
                    }
                }
            }
            return;
        }
        match result {
            Ok(Some(account)) => {
                if let Some(a) = d.accounts.iter_mut().find(|a| a.id == id) {
                    *a = account
                } else if action == Action::Login {
                    d.accounts.push(account)
                }
                if action == Action::Login {
                    d.selected = id
                }
            }
            Ok(None) => {
                d.accounts.retain(|a| a.id != id);
                if d.selected == id {
                    d.selected = d.accounts.first().map_or(0, |a| a.id)
                }
            }
            Err(e) => {
                if let Some(a) = d.accounts.iter_mut().find(|a| a.id == id) {
                    a.status = e
                } else {
                    self.message = e
                }
            }
        }
    }
    fn visible(&self, p: usize) -> Vec<Account> {
        if self.demo {
            let (plan, labels, values) = match p {
                0 => ("Personal", vec!["5 horas", "Semanal"], [72, 51]),
                1 => ("Pro", vec!["Sesión", "Semanal"], [42, 63]),
                2 => ("Kimi", vec!["Mensual"], [81, 0]),
                _ => ("Google AI Pro", vec!["Gemini", "Claude"], [91, 54]),
            };
            let sample = |id, email: &str, plan: &str, values: [u32; 2]| Account {
                id,
                email: email.into(),
                plan: plan.into(),
                updated: now(),
                metrics: labels
                    .iter()
                    .enumerate()
                    .map(|(i, l)| (l.to_string(), values[i], Some(now() + [8100, 302400][i])))
                    .collect(),
                ..Default::default()
            };
            let mut accounts = vec![sample(1, "nico@example.com", plan, values)];
            if p == 0 {
                accounts.push(sample(2, "trabajo@example.com", "Trabajo", [94, 73]))
            }
            return accounts;
        }
        match p {
            0 => self.data.accounts.clone(),
            2 => self.data.kimi.clone().into_iter().collect(),
            3 => self.data.google.clone().into_iter().collect(),
            _ => vec![],
        }
    }
}

fn main() {
    ui::run()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn outage_does_not_invalidate_session_or_cache() {
        let mut s = State::default();
        s.data.google = Some(Account {
            id: google::ID,
            updated: 123,
            metrics: vec![("Gemini 5h".into(), 72, Some(456))],
            ..Default::default()
        });
        assert!(s.connectivity(true));
        s.start(Action::Read, 0);
        assert!(s.busy.is_none());
        let (tx, rx) = mpsc::channel();
        s.busy = Some(rx);
        tx.send((google::ID, Action::Read, Err(codex::RECONNECT)))
            .unwrap();
        drop(tx);
        assert!(s.connectivity(false));
        s.receive();
        assert!(s.refresh_pending);
        assert!(!s.connectivity(false));
        let a = s.data.google.unwrap();
        assert_eq!((a.updated, a.status), (123, ""));
        assert_eq!(a.metrics[0].1, 72);
    }
    #[test]
    fn alias_survives_refresh_but_never_follows_a_different_google_user() {
        let mut s = State {
            data: Settings::default(),
            demo: false,
            busy: None,
            message: "",
            ..Default::default()
        };
        let mut account = Account {
            id: google::ID,
            email: "test@example.org".into(),
            ..Default::default()
        };
        assert_eq!(account.label(true, 1), "Cuenta 1");
        s.apply(google::ID, Action::Login, Ok(Some(account.clone())));
        s.data.google.as_mut().unwrap().alias = "Trabajo".into();
        s.apply(google::ID, Action::Read, Ok(Some(account.clone())));
        let restored: Settings =
            serde_json::from_slice(&serde_json::to_vec(&s.data).unwrap()).unwrap();
        assert_eq!(restored.google.unwrap().label(true, 1), "Trabajo");
        account.email = "other@example.org".into();
        s.apply(google::ID, Action::Read, Ok(Some(account)));
        assert_eq!(s.data.google.unwrap().label(false, 1), "other@example.org");
    }
    #[test]
    fn notify_only_user_actions_and_distinguish_partial_login() {
        let mut a = Account::default();
        assert!(Notice::from_reply(google::ID, Action::Read, &Err("offline")).is_none());
        assert!(
            !Notice::from_reply(kimi::ID, Action::Login, &Err("invalid"))
                .unwrap()
                .success
        );
        assert!(
            !Notice::from_reply(1, Action::Login, &Ok(Some(a.clone())))
                .unwrap()
                .success
        );
        a.metrics.push(("5h".into(), 0, None));
        let n = Notice::from_reply(google::ID, Action::Login, &Ok(Some(a))).unwrap();
        assert!(n.success);
        assert_eq!(n.provider, "Antigravity");
    }
    #[test]
    fn independent_accounts_and_late_reply() {
        let mut s = State {
            data: Settings::default(),
            demo: false,
            busy: None,
            message: "",
            ..Default::default()
        };
        for id in [5, 7] {
            s.apply(
                id,
                Action::Login,
                Ok(Some(Account {
                    id,
                    ..Default::default()
                })),
            )
        }
        s.apply(5, Action::Read, Err(codex::RECONNECT));
        assert_eq!(s.data.accounts[1].status, "");
        s.apply(7, Action::Logout, Ok(None));
        s.apply(
            7,
            Action::Read,
            Ok(Some(Account {
                id: 7,
                ..Default::default()
            })),
        );
        assert_eq!(s.data.selected, 5);
        assert_eq!(s.data.accounts.len(), 1);
    }
}
