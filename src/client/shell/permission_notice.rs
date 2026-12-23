//! macOS: shows what the server found missing when it started (src/permissions.rs).
//!
//! The server starts before any client is attached, so it leaves the notice in
//! its status file. It goes on the same line as the integration check's notice,
//! after that check, and does not depend on the toast settings.

use super::*;

/// Longer than other notices: it is shown once.
const SHOWN_FOR: std::time::Duration = std::time::Duration::from_secs(15);

impl ClientShellState {
    /// Called on the client's tick; looks once per server start, also after a
    /// live update. Returns whether to repaint.
    pub(crate) fn tick_permission_notice(
        &mut self,
        take_notice: impl FnOnce() -> Option<String>,
    ) -> bool {
        if !self.active_endpoint_id.is_local()
            || self.auto_integrations.busy()
            || self.endpoint_error.is_some()
            || self.overlay.is_some()
        {
            return false;
        }
        let Some(boot_id) = self.snapshot.as_ref().map(|snapshot| &snapshot.boot_id) else {
            return false;
        };
        if self.permission_notice_boot_id.as_ref() == Some(boot_id) {
            return false;
        }
        self.permission_notice_boot_id = Some(boot_id.clone());
        let Some(notice) = take_notice() else {
            return false;
        };
        self.set_endpoint_error(notice);
        self.endpoint_error_deadline = Some(std::time::Instant::now() + SHOWN_FOR);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::shell::tests::snapshot;

    fn asked(state: &mut ClientShellState, notice: Option<&str>) -> Option<bool> {
        let mut asked = false;
        let repaint = state.tick_permission_notice(|| {
            asked = true;
            notice.map(str::to_owned)
        });
        asked.then_some(repaint)
    }

    #[test]
    fn the_notice_waits_for_the_integration_check_and_shows_once_per_server_start() {
        let mut config = ClientShellConfig::from_config(&Config::default());
        config.auto_install_integrations = false;
        let mut state = ClientShellState::new(config);
        state.set_snapshot(Box::new(snapshot()));
        state.overlay = None;
        assert_eq!(asked(&mut state, Some("early")), None);

        state.tick_auto_integrations();
        state.set_endpoint_error("klark added its hook to claude");
        assert_eq!(asked(&mut state, Some("early")), None);

        state.endpoint_error = None;
        assert_eq!(asked(&mut state, Some("run klark doctor")), Some(true));
        assert_eq!(state.endpoint_error.as_deref(), Some("run klark doctor"));
        state.endpoint_error = None;
        assert_eq!(asked(&mut state, Some("again")), None);

        let mut updated = snapshot();
        updated.boot_id = "boot-2".into();
        state.set_snapshot(Box::new(updated));
        state.endpoint_error = None;
        assert_eq!(asked(&mut state, None), Some(false));
        assert_eq!(state.endpoint_error, None);
    }
}
