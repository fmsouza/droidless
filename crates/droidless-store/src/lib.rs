//! The listing as files: the plan of a change to Play and its rendering as a diff.

mod build;
mod catalog;
mod codes;
pub mod declarations;
mod notes;
mod plan;
mod pool;
mod preflight;
pub mod provision;
mod pull;
mod push;
mod release;
mod remote;
mod render;
mod submit;
mod swap;
mod upload;
mod web;
mod web_parts;

#[cfg(test)]
mod fixture_test;

pub use build::{PlanOptions, plan};
pub use catalog::{Catalog, catalog_findings, read_catalog};
pub use codes::{codes_on_play, next_code};
pub use notes::release_notes;
pub use plan::{Action, FieldChange, NotChecked, RemoteOnly, StoreChange, StorePlan};
pub use preflight::{
    Check, Inputs, Severity, checks, declarations_done_checklist, failed,
    production_access_checklist, upload_key_checklist,
};
pub use pull::{PullItem, PullOptions, PullPlan, Pulled, pull, pull_plan};
pub use push::{MEDIA_WORKERS, PushOptions, Pushed, push, send_data_safety};
pub use release::{
    FormFactor, Rollout, Wanted, choose_release, form_factor, is_production, new_release,
    parse_status, refuse_production, rolled_out, write_release,
};
pub use remote::{Remote, read_remote};
pub use render::{RenderOptions, by_hand_lines, line_diff, render};
pub use submit::{Outcome, SubmitOptions, Submitted, refuse_unreviewed_release, submit};
pub use upload::{
    DebugFileKind, Expect, OnPlay, SentBundle, bundle_on_play, check_bundle, refuse_other_app,
    send_bundle, send_debug_file, version_code, would_send,
};
pub use web::{ConsolePage, WebStep, console_url};
pub use web_parts::{
    ByHand, SESSION_PARTS, Settings, Sorted, Unnamed, WebChange, WebParts, WebRead, WebState,
    WriteFailed, diff, web_checklist,
};
