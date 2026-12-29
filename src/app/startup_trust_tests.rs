use std::time::Duration;

use super::super::startup::tests::Fixture;
use crate::agent_trust::tests::{claude_screen, claude_worktree_screen, Sandbox};
use crate::api::schema::{
    AgentStartParams, AgentStartupTask, AgentTrustAnswer, ErrorResponse, Method, SuccessResponse,
    WorkspaceNewFolderParams,
};
use crate::config::AutoTrust;
use crate::detect::manifest::TrustStore;
use crate::detect::{Agent, AgentState};

const DOWN: &str = "\x1b[B";
const ENTER: &str = "\r";

struct Trust {
    pane: Fixture,
    sandbox: Sandbox,
    millis: u64,
}

impl Trust {
    /// Claude starting in a worktree of a repository it trusts, with a task.
    fn new() -> Self {
        let sandbox = Sandbox::new();
        sandbox.trust(TrustStore::Claude, &sandbox.main);
        Self {
            pane: Fixture::new(),
            sandbox,
            millis: 0,
        }
    }

    fn start(&mut self, forced: bool) {
        let pane_id = self.pane.pane_id.clone();
        self.pane.ok(Method::AgentStart(AgentStartParams {
            name: "reviewer".into(),
            kind: "claude".into(),
            pane_id,
            args: Vec::new(),
            timeout_ms: Some(60_000),
            wait_for_shell: false,
            prompt: Some("do it".into()),
            checkout: None,
            trust: forced,
        }));
        self.pane.started = std::time::Instant::now();
        let folder = self.sandbox.worktree.clone();
        self.probe(&folder);
        assert_eq!(self.pane.output(), "claude\r");
    }

    fn probe(&mut self, folder: &std::path::Path) {
        let process = self.sandbox.process(folder);
        if let Some(trust) = self
            .pane
            .app
            .startup_launches
            .get_mut(&self.pane.terminal_id)
            .and_then(|launch| launch.trust.as_mut())
        {
            trust.probe = Some(process);
        }
    }

    fn screen(&mut self, text: &str) {
        let screen = format!("\x1b[2J\x1b[H{}", text.replace('\n', "\r\n"));
        self.pane
            .runtime()
            .test_process_pty_bytes(screen.as_bytes());
    }

    fn dialog(&mut self, highlighted: usize) {
        let main = self.sandbox.main.to_string_lossy().into_owned();
        let worktree = self.sandbox.worktree.to_string_lossy().into_owned();
        self.screen(&claude_worktree_screen(&main, &worktree, highlighted));
        self.pane.detect(Agent::Claude, AgentState::Blocked);
    }

    /// Ticks until something is written, or long enough for nothing to be.
    fn step(&mut self) -> String {
        for _ in 0..40 {
            self.millis += 20;
            self.pane.tick(Duration::from_millis(self.millis));
            let output = self.pane.output();
            if !output.is_empty() {
                return output;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        String::new()
    }

    /// The agent takes the answer and shows its composer.
    fn closes(&mut self) {
        self.screen("❯ ");
        self.pane.detect(Agent::Claude, AgentState::Idle);
        assert_eq!(self.step(), "");
    }

    fn info(&self) -> (bool, Option<AgentTrustAnswer>) {
        let agent = &self.pane.app.collect_agent_infos()[0];
        (agent.trust_pending, agent.trust_answered)
    }
}

#[tokio::test]
async fn the_dialog_is_accepted_and_the_task_follows_once() {
    let mut test = Trust::new();
    test.start(false);
    assert_eq!(test.info(), (false, None));
    test.dialog(0);
    assert_eq!(test.info(), (true, None), "a caller must wait for klark");
    let waiting = test.pane.prompt("and then", false);
    assert!(waiting.try_recv().is_err(), "not refused as blocked");

    assert_eq!(test.step(), DOWN);
    // Nothing more until the screen shows the move.
    assert_eq!(test.step(), "");
    test.dialog(1);
    assert_eq!(test.step(), ENTER);
    assert_eq!(test.info(), (true, None), "not before the dialog closes");
    assert_eq!(test.step(), "", "the task never goes into the dialog");

    test.screen("❯ ");
    test.pane.detect(Agent::Claude, AgentState::Idle);
    assert_eq!(test.step(), "");
    assert_eq!(test.info(), (false, Some(AgentTrustAnswer::KnownWorktree)));
    // A second dialog is the person's.
    test.dialog(0);
    assert_eq!(test.step(), "");

    test.screen("❯ ");
    test.pane.detect(Agent::Claude, AgentState::Idle);
    test.pane
        .app
        .state
        .terminals
        .get_mut(&test.pane.terminal_id)
        .expect("terminal")
        .observe_managed_startup(true);
    test.pane.deliver(Duration::from_secs(5));
    let output = test.pane.output();
    let delivered = [std::mem::take(&mut test.pane.written), output.into_bytes()].concat();
    let delivered = String::from_utf8_lossy(&delivered);
    assert_eq!(delivered.matches("do it").count(), 1, "{delivered:?}");
    assert_eq!(
        test.pane.terminal().startup_task,
        Some(AgentStartupTask::Sent)
    );
}

/// Claude draws its dialog, then builds it again with the marker back on "No".
#[tokio::test]
async fn the_marker_going_back_is_followed() {
    let mut test = Trust::new();
    test.start(false);
    test.dialog(0);
    assert_eq!(test.step(), DOWN);
    test.dialog(1);
    test.millis += 20;
    test.pane.tick(Duration::from_millis(test.millis));
    assert_eq!(test.pane.output(), "", "not before the dialog has settled");
    test.dialog(0);
    assert_eq!(test.step(), DOWN);
    test.dialog(1);
    assert_eq!(test.step(), ENTER);
    // The Enter was dropped as well.
    test.dialog(0);
    assert_eq!(test.step(), DOWN);
    assert_eq!(test.info(), (true, None));
    test.dialog(1);
    assert_eq!(test.step(), ENTER);
    test.closes();
    assert_eq!(test.info(), (false, Some(AgentTrustAnswer::KnownWorktree)));
}

#[tokio::test]
async fn a_dialog_that_keeps_going_back_is_left_to_the_person() {
    let mut test = Trust::new();
    test.start(false);
    let mut keys = 0;
    loop {
        test.dialog(0);
        if test.step().is_empty() {
            break;
        }
        keys += 1;
        assert!(keys < 20, "never gives up");
        test.dialog(1);
        test.millis += 20;
        test.pane.tick(Duration::from_millis(test.millis));
    }
    assert_eq!(keys, 6);
    assert_eq!(test.info(), (false, None));
}

#[tokio::test]
async fn the_marker_not_moving_ends_it_without_enter() {
    let mut test = Trust::new();
    test.start(false);
    test.dialog(0);
    assert_eq!(test.step(), DOWN);
    test.millis += 3_000;
    assert_eq!(test.step(), "");
    test.dialog(1);
    assert_eq!(test.step(), "", "stopped for good");
    assert_eq!(test.info(), (false, None));
}

#[tokio::test]
async fn a_key_from_the_person_ends_it() {
    for after_our_key in [false, true] {
        let mut test = Trust::new();
        test.start(false);
        test.dialog(0);
        if after_our_key {
            assert_eq!(test.step(), DOWN);
            test.dialog(1);
        } else {
            test.pane.tick(Duration::from_millis(1));
        }
        test.pane.send_keys(&["up"]);
        test.pane.output();
        assert_eq!(test.step(), "", "after our key: {after_our_key}");
        assert_eq!(test.info(), (false, None));
    }
}

#[tokio::test]
async fn a_screen_that_changes_under_it_ends_it() {
    let mut test = Trust::new();
    test.start(false);
    test.dialog(0);
    assert_eq!(test.step(), DOWN);
    test.screen("Update available\n❯ 1. Update now");
    assert_eq!(test.step(), "");
    test.dialog(1);
    assert_eq!(test.step(), "");
}

#[tokio::test]
async fn nothing_is_answered_without_grounds() {
    // Untrusted repository, another folder in the dialog, and off.
    for case in ["untrusted", "other path", "off", "words"] {
        let mut test = Trust::new();
        if case == "untrusted" {
            std::fs::remove_file(test.sandbox.home.join(".claude.json")).expect("store");
        }
        if case == "off" {
            test.pane.app.state.auto_trust = AutoTrust::Off;
        }
        test.start(false);
        match case {
            "other path" => {
                let path = test.sandbox.main.to_string_lossy().into_owned();
                test.screen(&claude_screen(&path, 0));
            }
            "words" => test.screen("Trust this folder?\n❯ 1. Yes\n  2. No, exit\nesc to cancel"),
            _ => test.dialog(0),
        }
        test.pane.detect(Agent::Claude, AgentState::Blocked);
        assert_eq!(test.step(), "", "{case}");
        assert_eq!(test.info(), (false, None), "{case}");
    }
}

#[tokio::test]
async fn the_trust_flag_answers_with_the_setting_off() {
    let mut test = Trust::new();
    std::fs::remove_file(test.sandbox.home.join(".claude.json")).expect("store");
    test.pane.app.state.auto_trust = AutoTrust::Off;
    test.start(true);
    test.dialog(0);
    assert_eq!(test.step(), DOWN);
    test.dialog(1);
    assert_eq!(test.step(), ENTER);
    test.closes();
    assert_eq!(test.info().1, Some(AgentTrustAnswer::Flag));
}

#[tokio::test]
async fn asking_again_with_the_trust_flag_answers_the_waiting_dialog() {
    let mut test = Trust::new();
    test.pane.app.state.auto_trust = AutoTrust::Off;
    test.start(false);
    test.dialog(0);
    assert_eq!(test.step(), "");
    test.pane.send_keys(&["up"]);
    test.pane.output();

    let pane_id = test.pane.pane_id.clone();
    test.pane.ok(Method::AgentStart(AgentStartParams {
        name: "reviewer".into(),
        kind: "claude".into(),
        pane_id,
        args: Vec::new(),
        timeout_ms: Some(60_000),
        wait_for_shell: false,
        prompt: Some("do it".into()),
        checkout: None,
        trust: true,
    }));
    let folder = test.sandbox.worktree.clone();
    test.probe(&folder);
    assert_eq!(test.step(), DOWN);
    test.dialog(1);
    assert_eq!(test.step(), ENTER);
    test.closes();
    assert_eq!(test.info(), (false, Some(AgentTrustAnswer::Flag)));
}

#[tokio::test]
async fn an_agent_klark_did_not_start_is_left_alone() {
    let mut test = Trust::new();
    test.dialog(0);
    assert!(test.pane.app.startup_launches.is_empty());
    assert_eq!(test.step(), "");
}

#[tokio::test]
async fn only_the_first_launch_takes_the_new_folder() {
    let mut test = Trust::new();
    let workspace = test.pane.app.state.workspaces[0].id.clone();
    let folder = test.sandbox.main.parent().expect("root").join("new");
    std::fs::create_dir(&folder).expect("folder");
    test.pane.app.new_folders.insert(workspace, folder.clone());
    test.start(false);
    assert!(test.pane.app.new_folders.is_empty());
    test.probe(&folder);
    let path = folder.to_string_lossy().into_owned();
    test.screen(&claude_screen(&path, 1));
    assert_eq!(test.step(), ENTER);
    test.closes();
    assert_eq!(test.info().1, Some(AgentTrustAnswer::NewFolder));
}

#[tokio::test]
async fn workspace_create_makes_a_new_folder_or_fails() {
    let mut test = Trust::new();
    let folder = test.sandbox.main.parent().expect("root").join("project");
    let params = || WorkspaceNewFolderParams {
        path: folder.to_string_lossy().into_owned(),
        focus: false,
        label: None,
        env: Default::default(),
    };
    let response = test
        .pane
        .request(Method::WorkspaceCreateInNewFolder(params()));
    serde_json::from_str::<SuccessResponse>(&response).expect(&response);
    assert!(folder.is_dir());
    assert!(test
        .pane
        .app
        .new_folders
        .values()
        .any(|made| *made == folder));

    let response = test
        .pane
        .request(Method::WorkspaceCreateInNewFolder(params()));
    let error: ErrorResponse = serde_json::from_str(&response).expect(&response);
    assert_eq!(error.error.code, "new_folder_failed");
}
