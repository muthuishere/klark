use std::time::{Duration, Instant};

use bytes::Bytes;

use super::*;
use crate::api::schema::{ErrorResponse, Method, Request, SuccessResponse};
use crate::terminal::TerminalRuntime;
use crate::workspace::{Workspace, WorktreeSpaceMembership};

struct Fixture {
    app: App,
    rx: tokio::sync::mpsc::Receiver<Bytes>,
    pane_id: String,
    terminal_id: TerminalId,
    dir: PathBuf,
    started: Instant,
    written: Vec<u8>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("klark-checkout-task-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("checkout")).expect("temp dir");
        let (_api_tx, api_rx) = tokio::sync::mpsc::unbounded_channel();
        let mut app = App::new(
            &crate::config::Config::default(),
            crate::app::AppPolicy::TEST,
            None,
            api_rx,
            crate::api::EventHub::default(),
        );
        let mut workspace = Workspace::test_new("agent");
        workspace.worktree_space = Some(WorktreeSpaceMembership {
            key: "repo".into(),
            label: "repo".into(),
            repo_root: dir.join("repo"),
            checkout_path: dir.join("checkout"),
            is_linked_worktree: true,
        });
        app.state.workspaces = vec![workspace];
        app.state.ensure_test_terminals();
        app.state.active = Some(0);
        app.state.selected = 0;
        app.state.msg_config.min_gap_secs = 0;
        app.checkout_records = CheckoutRecords::new(Some(dir.join("tasks.json")));
        let root = app.state.workspaces[0].tabs[0].root_pane;
        let terminal_id = app.state.workspaces[0].tabs[0].panes[&root]
            .attached_terminal_id
            .clone();
        let (runtime, rx) = TerminalRuntime::test_with_channel(80, 24);
        app.terminal_runtimes.insert(terminal_id.clone(), runtime);
        let pane_id = app.public_pane_id(0, root).expect("public pane id");
        Self {
            app,
            rx,
            pane_id,
            terminal_id,
            dir,
            started: Instant::now(),
            written: Vec::new(),
        }
    }

    fn params(&self, name: &str, any_name: bool, prompt: Option<&str>) -> AgentStartParams {
        AgentStartParams {
            trust: false,
            name: name.into(),
            kind: "opencode".into(),
            pane_id: self.pane_id.clone(),
            args: Vec::new(),
            timeout_ms: Some(60_000),
            wait_for_shell: false,
            prompt: prompt.map(str::to_owned),
            checkout: Some(AgentCheckoutStart { any_name }),
        }
    }

    fn request(&mut self, params: AgentStartParams) -> String {
        self.started = Instant::now();
        self.app.handle_api_request(Request {
            id: "t".into(),
            method: Method::AgentStart(params),
        })
    }

    /// Returns whether the agent was reused and what became of the task.
    fn start(&mut self, prompt: Option<&str>) -> (bool, Option<AgentTaskStatus>) {
        let params = self.params("reviewer", true, prompt);
        self.answer(params)
    }

    fn answer(&mut self, params: AgentStartParams) -> (bool, Option<AgentTaskStatus>) {
        let response = self.request(params);
        let success: SuccessResponse = serde_json::from_str(&response).expect(&response);
        let ResponseResult::AgentStarted { reused, task, .. } = success.result else {
            panic!("expected agent_started: {response}");
        };
        (reused, task.map(|task| task.status))
    }

    fn output(&mut self) -> String {
        while let Ok(write) = self.rx.try_recv() {
            self.written.extend_from_slice(&write);
        }
        String::from_utf8_lossy(&std::mem::take(&mut self.written)).into_owned()
    }

    /// The agent shows up idle and everything held for it is delivered.
    fn become_ready(&mut self) {
        self.app
            .state
            .terminals
            .get_mut(&self.terminal_id)
            .expect("terminal")
            .set_detected_state(Some(Agent::OpenCode), crate::detect::AgentState::Idle);
        let give_up = Instant::now() + Duration::from_secs(10);
        while !self.app.startup_launches.is_empty() {
            assert!(Instant::now() < give_up, "held input was never delivered");
            self.app
                .advance_startups(self.started + Duration::from_secs(4));
            while let Ok(write) = self.rx.try_recv() {
                self.written.extend_from_slice(&write);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The agent's process ends and the pane is a shell again.
    fn agent_exits(&mut self) {
        self.app
            .state
            .terminals
            .get_mut(&self.terminal_id)
            .expect("terminal")
            .end_departed_launch();
    }

    fn record(&self) -> CheckoutRecord {
        self.app
            .checkout_records
            .get(&self.dir.join("checkout"))
            .expect("readable records")
            .expect("a record")
    }

    fn state(&self) -> AgentStartupTask {
        self.record().task.expect("a task").state
    }
}

#[tokio::test]
async fn a_repeated_start_delivers_the_task_once() {
    let mut pane = Fixture::new("repeat");
    assert_eq!(
        pane.start(Some("do it")),
        (false, Some(AgentTaskStatus::Held))
    );
    // Recorded before any of it is typed.
    assert_eq!(pane.state(), AgentStartupTask::Held);
    assert_eq!(pane.output(), "opencode\r");
    assert_eq!(
        pane.start(Some("do it")),
        (true, Some(AgentTaskStatus::Held))
    );
    pane.become_ready();
    assert_eq!(pane.output(), "do it\r");
    assert_eq!(pane.state(), AgentStartupTask::Sent);

    assert_eq!(
        pane.start(Some("do it")),
        (true, Some(AgentTaskStatus::Sent))
    );
    assert_eq!(
        pane.start(Some("something else")),
        (true, Some(AgentTaskStatus::Different))
    );
    assert_eq!(pane.start(None), (true, None));
    assert_eq!(pane.output(), "");
    assert_eq!(pane.app.state.workspaces[0].tabs.len(), 1);
}

#[tokio::test]
async fn a_renamed_agent_is_still_the_checkouts_agent() {
    let mut pane = Fixture::new("renamed");
    pane.start(Some("do it"));
    pane.become_ready();
    pane.app
        .state
        .terminals
        .get_mut(&pane.terminal_id)
        .expect("terminal")
        .set_agent_name("renamed".into());
    pane.output();

    // The name was given, and it is the one the agent was started as.
    let params = pane.params("reviewer", false, Some("do it"));
    assert_eq!(pane.answer(params), (true, Some(AgentTaskStatus::Sent)));
    assert_eq!(pane.output(), "");
}

#[tokio::test]
async fn a_task_recorded_before_a_crash_is_not_sent_again() {
    let mut pane = Fixture::new("crash");
    pane.app
        .checkout_records
        .put(
            &pane.dir.join("checkout"),
            CheckoutRecord {
                agent_name: "reviewer".into(),
                kind: "opencode".into(),
                terminal_id: "gone".into(),
                pane_id: "gone".into(),
                task: Some(TaskRecord {
                    sha256: task_hash("do it"),
                    state: AgentStartupTask::Held,
                    at: 1,
                }),
            },
        )
        .expect("seeded record");

    assert_eq!(
        pane.start(Some("do it")),
        (false, Some(AgentTaskStatus::Unknown))
    );
    pane.become_ready();
    assert_eq!(pane.output(), "opencode\r");
    // Asking again does not turn the doubt into a delivery.
    assert_eq!(
        pane.start(Some("do it")),
        (true, Some(AgentTaskStatus::Unknown))
    );
    assert_eq!(pane.output(), "");
}

#[tokio::test]
async fn a_new_agent_gets_the_task_its_predecessor_got() {
    let mut pane = Fixture::new("gone");
    pane.start(Some("do it"));
    pane.become_ready();
    pane.agent_exits();
    pane.output();

    assert_eq!(
        pane.start(Some("do it")),
        (false, Some(AgentTaskStatus::Held))
    );
    pane.become_ready();
    assert_eq!(pane.output(), "opencode\rdo it\r");
}

#[tokio::test]
async fn a_launch_that_fails_leaves_the_task_to_be_sent_again() {
    let mut pane = Fixture::new("failed");
    pane.start(Some("do it"));
    pane.agent_exits();
    pane.app
        .advance_startups(pane.started + Duration::from_secs(1));
    assert_eq!(pane.state(), AgentStartupTask::Failed);
}

#[tokio::test]
async fn a_task_is_given_to_a_live_agent_that_never_had_one() {
    let mut pane = Fixture::new("live");
    assert_eq!(pane.start(None), (false, None));
    pane.become_ready();
    pane.output();

    assert_eq!(
        pane.start(Some("do it")),
        (true, Some(AgentTaskStatus::Held))
    );
    assert_eq!(
        pane.start(Some("do it")),
        (true, Some(AgentTaskStatus::Held))
    );
    let give_up = Instant::now() + Duration::from_secs(10);
    while pane.state() == AgentStartupTask::Held {
        assert!(Instant::now() < give_up, "never submitted");
        if let Ok(event) = pane.app.event_rx.try_recv() {
            pane.app.handle_internal_event(event);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(pane.state(), AgentStartupTask::Sent);
    assert_eq!(pane.output(), "do it\r");
}

#[tokio::test]
async fn nothing_is_typed_when_the_record_cannot_be_written() {
    let mut pane = Fixture::new("unwritable");
    std::fs::write(pane.dir.join("file"), "").expect("file");
    // A file where the folder should be.
    pane.app.checkout_records = CheckoutRecords::new(Some(pane.dir.join("file/tasks.json")));
    let params = pane.params("reviewer", true, Some("do it"));
    let response = pane.request(params);
    let error: ErrorResponse = serde_json::from_str(&response).expect(&response);
    assert_eq!(error.error.code, "checkout_record_failed");
    pane.become_ready();
    assert!(!pane.output().contains("do it"));
}

#[tokio::test]
async fn a_second_plain_start_of_a_pending_launch_answers_with_that_agent() {
    let mut pane = Fixture::new("pending");
    let mut params = pane.params("reviewer", true, Some("do it"));
    params.checkout = None;
    assert_eq!(pane.answer(params.clone()), (false, None));
    assert_eq!(pane.answer(params.clone()), (true, None));

    let plain = AgentStartParams {
        prompt: None,
        ..params.clone()
    };
    let response = pane.request(plain);
    let error: ErrorResponse = serde_json::from_str(&response).expect(&response);
    assert_eq!(error.error.code, "agent_name_taken");
    let other_task = AgentStartParams {
        prompt: Some("other".into()),
        ..params.clone()
    };
    let response = pane.request(other_task);
    let error: ErrorResponse = serde_json::from_str(&response).expect(&response);
    assert_eq!(error.error.code, "agent_start_prompt_differs");
    let other_name = AgentStartParams {
        name: "other".into(),
        ..params
    };
    let response = pane.request(other_name);
    let error: ErrorResponse = serde_json::from_str(&response).expect(&response);
    assert_eq!(error.error.code, "agent_pane_busy");

    pane.become_ready();
    assert_eq!(pane.output(), "opencode\rdo it\r");
}

#[test]
fn records_outlive_the_server_and_go_with_the_checkout() {
    let dir = std::env::temp_dir().join(format!("klark-checkout-records-{}", std::process::id()));
    let checkout = dir.join("checkout");
    std::fs::create_dir_all(&checkout).expect("temp dir");
    let path = dir.join("tasks.json");
    let record = CheckoutRecord {
        agent_name: "reviewer".into(),
        kind: "opencode".into(),
        terminal_id: "t".into(),
        pane_id: "p".into(),
        task: None,
    };
    CheckoutRecords::new(Some(path.clone()))
        .put(&checkout, record)
        .expect("written");

    let mut reloaded = CheckoutRecords::new(Some(path.clone()));
    assert!(reloaded.get(&checkout).expect("readable").is_some());
    // The folder is deleted before the record is.
    std::fs::remove_dir(&checkout).expect("remove checkout");
    reloaded.remove(&checkout);
    assert!(CheckoutRecords::new(Some(path))
        .get(&checkout)
        .expect("readable")
        .is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_task_is_planned_from_its_record() {
    let task = |state| TaskRecord {
        sha256: "a".into(),
        state,
        at: 0,
    };
    let status = |recorded: Option<TaskRecord>, sha: &str, pending, alive| match plan_task(
        recorded.as_ref(),
        sha,
        pending,
        alive,
    ) {
        TaskPlan::Send => None,
        TaskPlan::Report(status) => Some(status),
    };
    use AgentStartupTask::{Failed, Held, Sent};
    assert_eq!(status(None, "a", false, true), None);
    assert_eq!(status(Some(task(Failed)), "a", false, true), None);
    assert_eq!(
        status(Some(task(Sent)), "a", false, true),
        Some(AgentTaskStatus::Sent)
    );
    assert_eq!(status(Some(task(Sent)), "a", false, false), None);
    assert_eq!(
        status(Some(task(Sent)), "b", false, true),
        Some(AgentTaskStatus::Different)
    );
    assert_eq!(status(Some(task(Sent)), "b", false, false), None);
    assert_eq!(
        status(Some(task(Held)), "a", true, true),
        Some(AgentTaskStatus::Held)
    );
    assert_eq!(
        status(Some(task(Held)), "a", false, false),
        Some(AgentTaskStatus::Unknown)
    );
}

#[tokio::test]
async fn a_task_waits_out_a_startup_dialog() {
    let mut pane = Fixture::new("dialog");
    pane.start(Some("do it"));
    pane.output();
    pane.app
        .state
        .terminals
        .get_mut(&pane.terminal_id)
        .expect("terminal")
        .set_detected_state(Some(Agent::OpenCode), crate::detect::AgentState::Blocked);
    pane.app
        .advance_startups(pane.started + Duration::from_secs(4));
    assert_eq!(
        pane.start(Some("do it")),
        (true, Some(AgentTaskStatus::Held))
    );
    assert_eq!(pane.state(), AgentStartupTask::Held);
    assert_eq!(pane.output(), "");

    pane.become_ready();
    assert_eq!(pane.output(), "do it\r");
    assert_eq!(pane.state(), AgentStartupTask::Sent);
}

#[tokio::test]
async fn a_pane_closed_while_its_task_is_held_leaves_it_to_be_sent_again() {
    let mut pane = Fixture::new("closed");
    pane.start(Some("do it"));
    // Closing a pane shuts its runtime down with what it held.
    pane.app.terminal_runtimes.remove(&pane.terminal_id);
    pane.app
        .advance_startups(pane.started + Duration::from_secs(1));
    assert_eq!(pane.state(), AgentStartupTask::Failed);
}
