//! Behaviour tests of the studio: opening and finding a workspace, the repo lock, the command
//! pipeline and what hangs on them, the staged check, new records and the hook.

mod approve;
mod boundary;
mod changes;
mod check;
mod commit;
mod common;
mod diff;
mod discard;
mod git_settings;
mod git_write;
mod helper;
mod history;
mod hook;
mod ids;
mod lifecycle;
mod lock;
mod log;
mod new;
mod pipeline;
mod propose;
mod propose_refusals;
mod pull;
mod push;
mod rename;
mod repo;
mod review;
mod session;
mod session_errors;
mod sessions;
mod sessions_helper;
mod staged;
mod undo;
mod verdict;
mod workspace;
mod writers;
