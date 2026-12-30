//! Settings, the phone page, pushes and your git identity.

use std::sync::PoisonError;

use tower_core::view::{RemoteInfo, Settings};
use tower_core::{Lang, tr};

use crate::{Result, Supervisor, environment, inner, invalid, remote, run};

impl Supervisor {
    pub fn settings(&self) -> Settings {
        self.inner.settings()
    }

    /// Pi for an explicit login, even while the background check still describes a previous executable.
    pub fn pi_program(&self) -> Option<std::path::PathBuf> {
        self.inner.pi_program()
    }

    /// The interface language from the settings.
    pub fn lang(&self) -> Lang {
        self.inner.lang()
    }

    /// Saves settings. A language change applies to everything created from
    /// now on and to everything derived on read; the shell rebuilds its menu.
    ///
    /// Returns the same numbered settings reading that was sent to open screens.
    pub fn save_settings(&self, mut settings: Settings) -> Result<(u64, Settings)> {
        // Errors speak the language being chosen, so switching reads right.
        let lang = settings.lang();
        if settings.max_concurrent == 0 || settings.max_concurrent > 10 {
            return Err(invalid(tr!(lang, "并发上限必须在 1 到 10 之间", "Concurrent goals must be between 1 and 10")));
        }
        let push = settings.push_url.trim();
        if !push.is_empty() && !crate::inner::push_url_allowed(push) {
            return Err(invalid(tr!(
                lang,
                "推送地址必须是 https（或本机、Tailscale 上的 http）",
                "The push address must use https (or http on this Mac or Tailscale)"
            )));
        }
        for ext in self.inner.extensions(&settings).iter().skip(1) {
            if !ext.is_file() {
                let path = ext.display();
                return Err(invalid(tr!(lang, "找不到扩展文件：{path}", "Extension file not found: {path}")));
            }
        }
        self.change_settings(move |before| {
            // An ordinary form may have been open since before the last pairing reset.
            settings.remote_token.clone_from(&before.remote_token);
            if settings.remote_enabled && settings.remote_token.is_empty() {
                settings.remote_token = remote::new_token();
            }
            settings
        })
    }

    fn change_settings(&self, change: impl FnOnce(&Settings) -> Settings) -> Result<(u64, Settings)> {
        // Merge the fields owned by the supervisor under the same writer lock as the save.
        let (before, settings) = self.inner.store(|s| {
            let before = s.settings()?;
            let settings = change(&before);
            s.save_settings(&settings)?;
            Ok((before, settings))
        })?;
        self.inner.forget_models();
        let receipt = self.inner.emit_settings();
        if remote_fields(&before) != remote_fields(&settings) {
            // Saved either way; Settings shows why the page is not served.
            let _ = self.apply_remote();
        }
        // Read-time text (card titles and Tower's own choices, goal labels)
        // is re-sent so open screens switch language without a reload.
        if before.lang() != settings.lang() {
            self.inner.say_push();
            self.inner.emit_inbox();
            for goal in self.goals().unwrap_or_default() {
                self.inner.emit_goal_now(&goal.id);
            }
        }
        let inner = self.inner.clone();
        self.inner.runtime.spawn(async move { run::schedule(&inner).await });
        self.look_again();
        Ok(receipt)
    }

    /// Looks at the environment again, in the background: what changed is sent.
    pub(crate) fn look_again(&self) {
        let inner = self.inner.clone();
        self.inner.runtime.spawn(async move {
            if let Err(e) = environment::check(&inner).await {
                tracing::warn!(error = %e, "could not look at the environment");
            }
        });
    }

    /// Starts or stops the phone page according to the settings. When it
    /// cannot start, the reason is kept for Settings (and returned).
    ///
    /// A save and the 20-second check can both call this; they run one at a
    /// time. Working out where to listen can wait on Tailscale, so it runs
    /// before the lock; the settings are read again under the lock, and a
    /// change in between starts over. Every start and stop so uses settings
    /// read under the lock, and a save applies after it is stored: when a
    /// save returns, the page follows it (an apply already under way may
    /// first finish with the settings before it) (F-143). A page the
    /// settings no longer describe (another token, no local network) stops
    /// before Tailscale is asked, not after (F-146).
    pub(crate) fn apply_remote(&self) -> Result<()> {
        let applied = self.apply_remote_now();
        self.inner.set_desk(|d| d.phone = self.inner.remote.problem());
        applied
    }

    fn apply_remote_now(&self) -> Result<()> {
        loop {
            {
                let _one_at_a_time = self.inner.remote_apply.lock().unwrap_or_else(PoisonError::into_inner);
                if self.remote_settings_changed(&self.inner.settings()) {
                    self.inner.remote.stop();
                }
            }
            let s = self.inner.settings();
            let hosts = if s.remote_enabled {
                remote::listen_hosts(&self.inner.env, s.remote_local_network)
            } else {
                Vec::new()
            };
            let _one_at_a_time = self.inner.remote_apply.lock().unwrap_or_else(PoisonError::into_inner);
            if remote_fields(&self.inner.settings()) == remote_fields(&s) {
                return self.apply_remote_with(&s, hosts);
            }
        }
    }

    /// `apply_remote` with the settings and hosts it read, under its lock.
    fn apply_remote_with(&self, s: &Settings, hosts: Vec<String>) -> Result<()> {
        if self.inner.is_quitting() {
            self.inner.remote.stop();
            return Ok(());
        }
        let lang = self.inner.lang();
        if !s.remote_enabled {
            self.inner.remote.stop();
            self.inner.remote.set_problem(None);
            return Ok(());
        }
        if hosts.is_empty() {
            self.inner.remote.stop();
            let problem = tr!(
                lang,
                "Tailscale 没有连接，手机页面没有开启。打开 Tailscale，或在下面允许本地网络（令牌会以明文经过局域网）。",
                "Tailscale is not connected, so the phone page is off. Open Tailscale, or allow the local network below (the token then crosses it unencrypted)."
            );
            self.inner.remote.set_problem(Some(problem.clone()));
            return Err(invalid(problem));
        }
        if self.inner.remote.hosts() == hosts && !self.remote_settings_changed(s) {
            return Ok(());
        }
        self.inner.remote.start(&self.inner, &hosts, s.remote_port, s.remote_token.clone()).map_err(|e| {
            let problem = tr!(
                lang,
                "无法在端口 {port} 上提供手机页面：{e}",
                "Could not serve the phone page on port {port}: {e}",
                port = s.remote_port
            );
            self.inner.remote.set_problem(Some(problem.clone()));
            invalid(problem)
        })?;
        *self.inner.remote_applied.lock().unwrap_or_else(PoisonError::into_inner) = Some(remote_fields(s));
        Ok(())
    }

    fn remote_settings_changed(&self, s: &Settings) -> bool {
        self.inner.remote_applied.lock().unwrap_or_else(PoisonError::into_inner).as_ref() != Some(&remote_fields(s))
    }

    /// How to open the phone page on this network.
    pub fn remote_info(&self) -> RemoteInfo {
        let s = self.inner.settings();
        if !s.remote_enabled {
            return RemoteInfo {
                enabled: false,
                links: Vec::new(),
                qr_svg: String::new(),
                tailscale: false,
                kinds: Vec::new(),
                problem: None,
            };
        }
        let tailscale_ip = remote::tailscale_ip(&self.inner.env);
        // Read together: a start or stop in between would show links beside the reason there are none (F-145).
        let (problem, hosts) = {
            let _one_at_a_time = self.inner.remote_apply.lock().unwrap_or_else(PoisonError::into_inner);
            (self.inner.remote.problem(), self.inner.remote.hosts())
        };
        // Only addresses it actually listens on, and that work now.
        let addrs: Vec<String> = hosts.into_iter().filter(|h| h != "127.0.0.1").collect();
        let is_ts = |a: &str| tailscale_ip.as_deref() == Some(a);
        let tailscale = addrs.first().is_some_and(|a| is_ts(a));
        let links: Vec<String> =
            addrs.iter().map(|a| format!("http://{a}:{}/#{}", s.remote_port, s.remote_token)).collect();
        let kinds = addrs.iter().map(|a| if is_ts(a) { "tailscale" } else { "lan" }.to_string()).collect();
        let qr_svg = links.first().map(|l| remote::qr_svg(l)).unwrap_or_default();
        RemoteInfo { enabled: true, links, qr_svg, tailscale, kinds, problem }
    }

    /// Sets your git name and email (global configuration), at your request
    /// from the environment check, so accepted work is committed as you.
    /// With `project`, only that project's repository gets it (a work
    /// identity for a work repository); without, git's global configuration.
    pub fn set_git_identity(&self, name: &str, email: &str, project: Option<&str>) -> Result<()> {
        let lang = self.inner.lang();
        let (name, email) = (name.trim(), email.trim());
        if name.is_empty() || name.contains(['\n', '\r']) {
            return Err(invalid(tr!(lang, "写下你的名字", "Enter your name")));
        }
        if !email.contains('@') || email.contains(char::is_whitespace) {
            return Err(invalid(tr!(lang, "写下有效的邮箱", "Enter a valid email address")));
        }
        match project {
            Some(id) => {
                let root = self.inner.store(|s| s.project(id))?.root;
                self.inner.git.set_repo_identity(std::path::Path::new(&root), name, email)?;
            }
            None => self.inner.git.set_global_identity(name, email)?,
        }
        self.look_again();
        Ok(())
    }

    /// Sends a test push only if the configured address still matches the one the user saw.
    pub async fn test_push(&self, expected: &str) -> Result<()> {
        let s = self.inner.settings();
        let lang = s.lang();
        let url = s.push_url.trim().to_string();
        if url.is_empty() {
            return Err(invalid(tr!(lang, "先填写推送地址", "Enter a push address first")));
        }
        if url != expected.trim() {
            return Err(invalid(tr!(
                lang,
                "推送地址已更改，请确认后重试",
                "Push address changed. Check it and try again."
            )));
        }
        let title = "Tower".to_string();
        let body = tr!(lang, "测试推送：能看到这条就说明推送可用", "Test push: if you can read this, pushes work");
        let result = tokio::task::spawn_blocking(move || inner::send_push(&url, &title, &body, None))
            .await
            .map_err(|e| invalid(e.to_string()))?;
        self.inner.record_push(result.clone());
        result.map_err(|e| invalid(e.text(lang)))
    }

    /// A new pairing secret: phones paired before must pair again.
    pub fn reset_remote_token(&self) -> Result<(u64, Settings)> {
        self.change_settings(|current| Settings { remote_token: remote::new_token(), ..current.clone() })
    }
}

/// What the phone page is started with: a change to any of these starts or stops it again.
fn remote_fields(s: &Settings) -> (bool, bool, u16, String) {
    (s.remote_enabled, s.remote_local_network, s.remote_port, s.remote_token.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn test_push_does_not_follow_a_changed_topic() {
        let tmp = tempfile::tempdir().unwrap();
        let (sup, _) = crate::schedule::tests::supervisor(&tmp).await;
        sup.save_settings(Settings { push_url: "http://127.0.0.1:0/current".into(), ..sup.settings() }).unwrap();
        let error = sup.test_push("http://127.0.0.1:0/previous").await.unwrap_err();
        assert!(error.to_string().contains("Push address changed"), "{error}");
        assert!(sup.snapshot().unwrap().desk.push.is_none());
    }
}
