//! droidless-play-gen: turns Google's androidpublisher v3 discovery document into the Rust code of
//! `droidless-play`. A developer tool, run by `just gen-api`; never part of the shipped binary.

#[cfg_attr(not(test), expect(dead_code, reason = "wired into main by Task 8"))]
mod emit;
#[cfg_attr(not(test), expect(dead_code, reason = "wired into main by Task 8"))]
mod methods;
#[cfg_attr(not(test), expect(dead_code, reason = "wired into main by Task 8"))]
mod model;
#[cfg_attr(not(test), expect(dead_code, reason = "wired into main by Task 8"))]
mod names;
#[cfg_attr(not(test), expect(dead_code, reason = "wired into main by Task 8"))]
mod types;

fn main() {}
