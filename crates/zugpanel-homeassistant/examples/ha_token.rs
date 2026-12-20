// Prints a token for the test home assistant, dev/scripts/run-ha.sh uses it
// The helper that makes the token is shared with the live tests

#![allow(dead_code)]

#[path = "../tests/common/mod.rs"]
mod common;

fn main() {
    println!("{}", common::token());
}
