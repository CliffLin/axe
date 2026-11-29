//! The `axe` binary's library: the adapters over axe-core (the HTTP server,
//! the Telegram gateway, the node and the CLI). axe-core's modules are
//! re-exported at the root so `axe::db`, `crate::bot` and the like name
//! one module wherever they are used.
pub use axe_core::{
    activity, admission, ask, blob, blob_refs, board, bot, channel, client, config, core, db, doc,
    failure, flow, form, goal, goal_board, harness, housekeeping, metrics, node_metrics,
    owner_views, project, remote, repo, retention, routine, rule, run_meta, runtime,
    runtime_config, schedule, sealed, service, subscription, task_policy, trace, transcribe, url,
    usage, version,
};

pub mod agent_proc;
pub mod cli;
pub mod context;
pub mod dispatch;
pub mod login;
pub mod run_log;
pub mod run_workspace;
pub mod server;
pub mod skill;
pub mod task_inbox;
#[cfg(feature = "telegram")]
pub mod telegram;
pub mod tg_board;
pub mod upgrade;
#[cfg(feature = "embed-ui")]
pub mod web;
pub mod workspace;
pub mod worktree;

pub mod node_link;

pub mod runtime_views;
