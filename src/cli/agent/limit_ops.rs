//! The real side of the usage-limit handler (klark#84): the agent calls the
//! handler's trait needs, built from the same code `klark agent model
//! --restart` and `klark agent start` use. Every call is scoped to the
//! session that owns the pane.

use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;

use crate::api::schema::{
    AgentReadParams, AgentSendKeysParams, Method, PaneProcessInfoParams, ReadFormat,
    ReadSource, Request,
};
use crate::limit_handler::{Ops, PaneCtx};

const ID: &str = "server:limit-handler";

pub(crate) struct RealOps;

fn scoped<T>(ctx: &PaneCtx, f: impl FnOnce() -> T) -> T {
    let socket = crate::agent_index::session_socket(&ctx.session);
    super::super::target::with_session_socket(socket, f)
}

fn request(method: Method) -> std::io::Result<Value> {
    super::super::send_request(&Request { id: ID.into(), method })
}

fn error_text(response: &Value) -> Option<String> {
    response.get("error").map(|e| {
        e["message"].as_str().or(e["code"].as_str()).unwrap_or("error").to_string()
    })
}

impl Ops for RealOps {
    fn on_path(&self, exe: &str) -> bool {
        crate::limit_handler::binary_on_path(exe)
    }

    fn read_screen(&self, ctx: &PaneCtx) -> Result<String, String> {
        scoped(ctx, || {
            let r = request(Method::AgentRead(AgentReadParams {
                target: ctx.pane.clone(),
                source: ReadSource::Visible,
                lines: Some(60),
                format: ReadFormat::Text,
                strip_ansi: true,
            }))
            .map_err(|e| e.to_string())?;
            if let Some(e) = error_text(&r) {
                return Err(e);
            }
            Ok(r["result"]["read"]["text"].as_str().unwrap_or_default().to_string())
        })
    }

    fn switch_model(&self, ctx: &PaneCtx, model: &str) -> Result<(), String> {
        scoped(ctx, || {
            let config = super::models::load()?;
            let cmd = super::models::ModelCmd {
                target: ctx.pane.clone(),
                model: model.to_string(),
                restart: true,
                live: false,
                wait: false,
                // The model is the owner's configured choice, not a typo to catch.
                force: true,
                json: true,
            };
            let r = super::models::switch(&cmd, &config, &ctx.pane).map_err(|e| e.to_string())?;
            match error_text(&r) {
                Some(e) => Err(e),
                None => Ok(()),
            }
        })
    }

    fn interrupt(&self, ctx: &PaneCtx) -> Result<(), String> {
        scoped(ctx, || {
            let r = request(Method::AgentSendKeys(AgentSendKeysParams {
                target: ctx.pane.clone(),
                keys: vec!["ctrl+c".into()],
            }))
            .map_err(|e| e.to_string())?;
            error_text(&r).map_or(Ok(()), Err)
        })
    }

    #[cfg(unix)]
    fn at_shell(&self, ctx: &PaneCtx) -> bool {
        scoped(ctx, || {
            request(Method::PaneProcessInfo(PaneProcessInfoParams { pane_id: Some(ctx.pane.clone()) }))
                .map(|r| super::process_info_shows_shell_initialization(&r["result"]["process_info"]))
                .unwrap_or(false)
        })
    }

    #[cfg(not(unix))]
    fn at_shell(&self, _ctx: &PaneCtx) -> bool {
        false
    }

    fn start_agent(&self, ctx: &PaneCtx, kind: &str, args: &[String]) -> Result<(), String> {
        scoped(ctx, || {
            match super::restart::start(&ctx.name, kind, &ctx.pane, args) {
                Ok(Ok(_)) => Ok(()),
                Ok(Err(failure)) => Err(error_text(&failure).unwrap_or_else(|| "start failed".into())),
                Err(e) => Err(e.to_string()),
            }
        })
    }

    fn queue(&self, ctx: &PaneCtx, text: &str) -> Result<(), String> {
        let to = format!("{}/{}/{}", crate::msg_cmd::my_machine(), ctx.session, ctx.name);
        crate::msg_queue::enqueue(
            &crate::msg_queue::queue_dir(),
            crate::msg_queue::now_ms(),
            &to,
            &ctx.session,
            &ctx.pane,
            crate::limit_handler::FROM,
            text,
            crate::msg_queue::FRAME_FYI,
            false,
        )
        .map(|_| ())
    }

    fn queued_for(&self, ctx: &PaneCtx) -> Vec<String> {
        crate::msg_queue::list(&crate::msg_queue::queue_dir())
            .into_iter()
            .filter(|i| i.session == ctx.session && i.pane == ctx.pane && i.from != crate::limit_handler::FROM)
            .map(|i| format!("from {}: {}", i.from, i.text))
            .collect()
    }

    fn git_summary(&self, cwd: &str) -> String {
        std::process::Command::new("git")
            .args(["-C", cwd, "status", "--short", "--branch"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    }

    fn write_handoff(&self, ctx: &PaneCtx, text: &str) -> Result<PathBuf, String> {
        let dir = crate::config::state_dir().join("limit-handoff");
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let name = format!(
            "{}-{}-{}.md",
            ctx.session.replace(['/', ' '], "_"),
            ctx.pane.replace(['/', ' '], "_"),
            crate::msg_queue::now_ms()
        );
        let path = dir.join(name);
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(path)
    }

    fn log(&self, ctx: &PaneCtx, line: &str) {
        tracing::info!(pane = %ctx.pane, session = %ctx.session, "limit handler: {line}");
        let to = format!("{}/{}/{}", crate::msg_cmd::my_machine(), ctx.session, ctx.name);
        crate::msg_cmd::note_limit_handler(&to, line);
    }

    fn sleep(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

