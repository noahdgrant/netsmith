//! How elaboration's work grows with a board's size (review finding 11): N capacitors across
//! one rail, so one large net (the rail's two sides), N parts, N relations of each kind. Work
//! is counted, never timed (AGENTS.md); `measured` prints timings and asserts nothing.

use netsmith_elaborate::{Choices, Elaborator, Work};

use crate::common::{def, with};

/// A board of `n` capacitors, each across the rail `.s`.
fn source(n: usize) -> String {
    let mut text = String::from(
        "import proof::sources::Rail\nimport proof::passive::Capacitor\nboard B {\n    .s: Rail { .voltage &= 5V }\n",
    );
    for i in 0..n {
        text.push_str(&format!("    .c{i}: Capacitor\n    .s.pos ~> .c{i} ~> .s.neg\n"));
    }
    text.push_str("}\n");
    text
}

/// Elaborates the board of `n` capacitors and gives what the run counted.
fn work(n: usize) -> Work {
    let checked = with(&source(n));
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let unit = def(&checked, "src::t", "B");
    let mut e = Elaborator::new(&checked.program, &checked.sources, unit);
    let done = e.run(&Choices::none());
    assert!(done.is_ok(), "{:?}", done.diagnostics);
    e.work()
}

/// Twice the parts is at most this many times the work. Linear work doubles; the rail's
/// fixed part (the rail, the board, a round or two of the driver more or less) makes it a
/// little less, and a `BTreeMap` lookup adds a log factor that is 1.1 at these sizes.
/// Quadratic work grows four times, so a factor of 2.5 tells the two apart with margin on
/// both sides.
const LINEAR: f64 = 2.5;

#[test]
fn work_grows_linearly_with_the_parts() {
    let (small, large) = (work(60), work(120));
    let ratio = |a: u64, b: u64| b as f64 / a.max(1) as f64;
    for (what, a, b) in [
        ("instances", small.instances, large.instances),
        ("statements", small.statements, large.statements),
        ("steps", small.steps, large.steps),
    ] {
        let r = ratio(a, b);
        println!("{what}: {a} -> {b} ({r:.2}x)");
        assert!(r <= LINEAR, "{what} grew {r:.2}x from 60 to 120 parts: {a} -> {b}");
    }
    assert_eq!(small.lists, large.lists, "the driver's rounds do not grow with the parts");
}

#[test]
#[ignore = "prints timings; run by hand"]
fn measured() {
    for n in [100, 200, 400, 800] {
        let checked = with(&source(n));
        let unit = def(&checked, "src::t", "B");
        let start = std::time::Instant::now();
        let mut e = Elaborator::new(&checked.program, &checked.sources, unit);
        e.run(&Choices::none());
        println!("N={n}: {:?} {:?}", start.elapsed(), e.work());
    }
}
