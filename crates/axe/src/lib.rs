//! The `axe` binary's library: the adapters over axe-core (the HTTP server,
//! the Telegram gateway, the node and the CLI). axe-core's modules are
//! re-exported at the root so `axe::db`, `crate::bot` and the like name
//! one module wherever they are used.
pub use axe_core::{
    activity, admission, ask, blob, blob_refs, board, bot, channel, client, config, core, db, doc,
    failure, flow, form, goal, goal_board, harness, housekeeping, metrics, node_metrics,
    owner_views, project, remote, repo, retention, routine, rule, run_meta, runtime,
    runtime_config, runtime_views, schedule, sealed, service, subscription, task_policy, trace,
    transcribe, url, usage, version,
};

pub mod cli;
pub mod login;
pub mod server;
pub mod skill;
pub use axe_node::{
    agent_proc, context, dispatch, node_link, run_log, run_workspace, task_inbox, workspace,
    worktree,
};
#[cfg(feature = "telegram")]
pub use axe_telegram::{telegram, tg_board};
pub mod upgrade;
#[cfg(feature = "embed-ui")]
pub mod web;
