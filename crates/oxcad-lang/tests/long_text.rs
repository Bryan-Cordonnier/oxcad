//! Texts long or deep enough to exhaust the stack or the patience. Alone: a stack overflow kills the whole test.

use oxcad_lang::{load, parse};
use std::time::{Duration, Instant};

fn read(value: &str) {
    let start = Instant::now();
    let text = format!("part \"x\" {{ params {{ a = {value} }} }}");
    assert_eq!(parse(&text).root.to_string(), text);
    if let Ok(part) = load(&text) {
        let _ = oxcad_model::Values::new(&part.params);
    }
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
}

#[test]
fn long_chains() {
    for link in [".a", "()", "[0]", "(1)", " + 1"] {
        read(&("a".to_string() + &link.repeat(100_000)));
    }
}

/// Long calculations on the left of each other: the tree is as deep as their sum.
#[test]
fn long_calculations_in_parentheses() {
    let depth = 30;
    read(&("(".repeat(depth) + "1" + &(" * 1".repeat(255) + &" + 1".repeat(255) + ")").repeat(depth)));
}

#[test]
fn many_lines() {
    let lines: String = (0..20_000).map(|i| format!("p{i} = {i}\n")).collect();
    read(&format!("0\n{lines}"));
}
