//! What a long call shares with whoever started it (ADR 0062): a way to be stopped, and a way
//! to say how far it has got.
//!
//! The checker, the solver, the design stage, the schematic's layout and the placer are single calls of
//! seconds to minutes with a result at the end. Stopping one must not mean a `Result` in
//! hundreds of functions, so the one who starts it installs a [`Cancel`] for the thread
//! ([`scope`]), the loops of the call ask [`checkpoint`] now and then, and a checkpoint that
//! finds the token set ends the call by unwinding with a [`Cancelled`] payload
//! (`std::panic::resume_unwind`, which does not run the panic hook, so nothing is printed). The
//! starter catches it with [`catch`] and drops what the call had made; a panic of any other
//! kind goes on up as it would have. The crates that use it keep no state outside the call
//! (no cache, no lock, no thread), so what an unwind passes is dropped and nothing is left half
//! done.
//!
//! A checkpoint outside any scope costs one thread-local read; inside one, a relaxed atomic add
//! (the count of checkpoints reached, which tests read) and a load. The results of a call that is not cancelled are the same bytes as without the
//! checkpoints: they only read.
//!
//! **Why the call is stopped by unwinding and not by a `Result`.** The long calls are `check`,
//! `solve`, the design stage and the layout, each a tree of hundreds of functions that return
//! values, not results. A `Result` through them would change every signature in five crates
//! and every test, to carry one case that stops the call and drops everything it made. The
//! unwind does exactly that, and drops it correctly because the crates keep no state outside the
//! call: no cache, no lock, no thread, no global (the only interior mutability is a `RefCell` or
//! a `Cell` local to one function's work). It needs `panic = "unwind"`, the default; the release
//! profile does not change it. The editor's `analysis::contained`, which turns a panic of the
//! analysis into a problem, passes a cancellation on. The token is a thread-local and not a
//! `&Cancel` parameter, for the same reason: `solve(board, catalogs)` is called from `fab`,
//! `build`, the editor, the examples and a hundred tests, and none of them has a token to pass.
//! The thread-local is set by one scope at the top of a job and nothing else reads it.
//!
//! **Where the checkpoints are, and what they cost.** One for each unit of work of about a
//! millisecond or more: each trial of the solver's search, each sweep of propagation and each
//! relation or balance it visits, each part and net of the design stage and of the pin checks,
//! each instance the checker makes, each sheet, pass and block of the layout and each of its
//! rule checks, each move of the placer and each ring of its legalising pass, and each test of
//! the router for its time. The ones that
//! matter are in the search; the others are there so that no stage is a place a cancel waits at.
//! Measured in a debug build on generated boards of the `big` fixture's shape
//! (`scripts/editor-verify-js/fixtures/big.mjs` with more rails; a throwaway timer):
//!
//! | Stage | 8 rails (89 parts) | 24 rails | 40 rails |
//! |---|---|---|---|
//! | check (file and modules) | 14 ms | 39 ms | 71 ms |
//! | solve | 2.6 s | 19.0 s | 51.8 s |
//! | design stage (with its export) | 5 ms | 23 ms | 68 ms |
//! | draw | 0.31 s | 0.44 s | 0.59 s |
//!
//! The solve is more than 99 % of the time that is not drawing, and inside it picking parts is
//! all of it: the 24-rail board has one group of 120 parts that share relations, and the search
//! over that group takes 18.3 s of the 19.0 (the coupling and the grouping 0.9 s, propagation,
//! verification and the level checks together under 0.1 s). Each trial of the search copies the
//! model and propagates, so the cost grows with the square of the board. A board with generic
//! parts adds the alternatives `recheck_alternatives` solves again, each a whole solve. A call
//! whose token is not cancelled gives the same bytes (the corpus drawings, the metrics and the
//! solver's picks are compared byte for byte in the `cancel.rs` tests of the crates).
//!
//! **One token for each job, and a job never stops another.** A scope replaces the token of the
//! scope around it. The analysis of the live project runs under a token of its own, which the
//! backend's `cancel_analysis` sets; it is not the token of the request that happened to
//! trigger it. A compare, a build, a fab and an order each run under the token of their
//! request, and the analysis a compare makes of a ref runs under the compare's.
//!
//! **Progress.** The solver counts what it can count as it goes, each count growing with a known
//! total: **parts prepared** (read from their catalogs, the first seconds of a big board),
//! **fields scanned** (finding which parts share relations, which takes seconds on a big board
//! and is done twice) and then **parts chosen**, of the parts to choose in the board (`41 of 118
//! parts chosen`). Measured on the 40-rail board in a debug build: the first line at 0 s, 0 of
//! 441 parts prepared; the search begins at 6 s and then counts about ten parts a second, slower
//! as the model grows. The search backs up, so the count is the most parts chosen at once, which
//! only grows: it stalls while the search backs up and does not go back. The groups of parts that
//! share relations are searched one after the other and the count runs over all of them. The
//! re-solves for generic parts (ADR 0047), made when the bill of materials or `fab` shows an
//! unresolved part and not when the board is analysed, report **alternative parts re-solved**
//! with no total, because the number of alternatives is not known before they are made; the
//! solve those make of the board does not report its own count, so the count of the board's
//! solve is not told again from zero. The drawing counts **sheets drawn**. A line is sent at most
//! once in 100 ms, except the first and the last of a step. No percentage is made up from them,
//! and none is shown.
//!
//! **Limits.** A call is stopped at its next checkpoint, so the latency is the longest stretch
//! between two: a trial of the search, and for a solver that is slower per trial than the board
//! measured here, longer. Nothing inside a single `try_candidate`, a single sheet's wire routing
//! or a single placer move is interruptible, and a cancel that arrives while the analysis is
//! writing its result (after its last checkpoint) is too late and is not applied: the analysis is
//! published whole, and `cancelled` in the answer of the route was true for a job that ended
//! anyway. The drawing of a sheet of a real board can be long between two checkpoints (the
//! layout's inner routing has none); its latency is not measured on a board of that kind.
//!
//! **A limit that keeps what was made** (issue #764). A cancel drops what the call made; a
//! [`Limit`] ends it early and keeps it, as the router's Stop keeps its copper. The one who
//! starts the call installs it for the thread ([`limited`]); the call asks [`spend`] for each
//! unit of its work and ends with what it has when one is refused, and asks [`spent`] before
//! it begins another try and begins none once it is true; nothing unwinds. A limit is a count
//! of units, never a time (ADR 0152): a unit is what the call says it is (the placer: a move
//! of the annealer, or a pose a legalising pass tries a part at), so where a call stops, and
//! what it gives, are the same on every machine. Its wall clock is only a hang guard
//! ([`DEFAULT_HANG_GUARD`]): past it [`spend`] refuses and [`hung`] is true, which the caller
//! reports as a fault, never as a result. The placer is its only user that stops on it: `fab`
//! and `dev board3d` run each board's placing under `--place-budget` (`place_budget` in
//! `netsmith.toml`). The solver's searches spend a unit for each trial too, though no caller
//! limits them.
//!
//! **What a step has found.** A [`Work`] may carry a `detail`, a sentence a person reads, for a
//! step whose count alone does not say whether it is going well: the placer says, after each
//! run, how many parts were still out and which. A sink that shows counts at a slower rate
//! shows a line with a detail always.
//!
//! **The router** reports `connections routed` of the lines it routes, each with a detail: the
//! try and the stage it is in, the line in hand, what is not routed and the tracks and vias so
//! far, at most once in two seconds, and what each try ended with. `fab` prints them as it prints
//! the placer's (`Board: routing: ...`). Its limit is its own work budget (`--route-budget`, a count of its search work), which
//! keeps what it routed, and its checkpoints are where it tests that time.
//!
//! **Pictures as well as counts** (issue #764). The placer and the router also hand what they
//! have made so far to a sink of the thread, the same way: `netsmith_pcb::watching_glimpses`
//! installs it, `show_glimpse` is given a glimpse made only when one watches, and making one only
//! reads. It is in `netsmith-pcb`, which knows parts and copper; this module does not. The
//! editor's PCB view draws them, and runs its placing under a token of its own that its Cancel
//! cancels.

use std::{
    cell::{Cell, RefCell},
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

/// A request to stop, shared by whoever may ask and the call that is asked. Cloning shares it.
///
/// It also counts the checkpoints that the calls under it have reached ([`Cancel::checkpoints`]),
/// which is how a test says how far a call went after a cancel: in checkpoints, which are the
/// same on every machine, and not in milliseconds, which are not.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<Shared>);

#[derive(Debug, Default)]
struct Shared {
    asked: AtomicBool,
    /// How many checkpoints under this token have been reached (the one that stopped the call
    /// included).
    reached: AtomicU64,
    /// The checkpoint that cancels the token when it is reached, 0 for none ([`Cancel::at_checkpoint`]).
    cancel_at: AtomicU64,
}

impl Cancel {
    pub fn new() -> Cancel {
        Cancel::default()
    }

    /// A token that cancels itself at the `n`th checkpoint a call under it reaches (`n` of at
    /// least 1), and that checkpoint stops the call: the call has reached `n` checkpoints when
    /// it ends, never more. For tests, which ask for a cancel at a known place of the work
    /// whatever the load of the machine, and not after a time.
    pub fn at_checkpoint(n: u64) -> Cancel {
        assert!(n >= 1, "checkpoints are counted from 1");
        let token = Cancel::new();
        token.0.cancel_at.store(n, Ordering::Relaxed);
        token
    }

    /// Ask the call that watches this to stop at its next checkpoint. It stays asked.
    pub fn cancel(&self) {
        self.0.asked.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.asked.load(Ordering::Relaxed)
    }

    /// How many checkpoints the calls under this token have reached, the one that stopped a
    /// call included. A call that is stopped by a token cancelled before it began has reached
    /// one.
    pub fn checkpoints(&self) -> u64 {
        self.0.reached.load(Ordering::Relaxed)
    }

    /// Counts one checkpoint reached, and says whether the call is to stop.
    fn reach(&self) -> bool {
        let n = self.0.reached.fetch_add(1, Ordering::Relaxed) + 1;
        if n == self.0.cancel_at.load(Ordering::Relaxed) {
            self.cancel();
        }
        self.is_cancelled()
    }
}

/// The payload a cancelled call unwinds with. [`catch`] tells it from a panic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("cancelled")
    }
}

impl std::error::Error for Cancelled {}

thread_local! {
    static CURRENT: RefCell<Option<Cancel>> = const { RefCell::new(None) };
    static WATCHED: Cell<bool> = const { Cell::new(false) };
    static SINK: RefCell<Option<Sink>> = const { RefCell::new(None) };
    static LIMIT: RefCell<Option<Running>> = const { RefCell::new(None) };
}

/// Puts the thread's token back to what it was, however the scope ends.
struct Restore(Option<Cancel>);

impl Drop for Restore {
    fn drop(&mut self) {
        let previous = self.0.take();
        WATCHED.with(|w| w.set(previous.is_some()));
        CURRENT.with(|c| *c.borrow_mut() = previous);
    }
}

/// Runs `work` with `token` as the thread's: a [`checkpoint`] in it unwinds once `token` is
/// cancelled. It replaces the token of an enclosing scope for as long as it runs (a job that
/// must not be stopped by its starter's token starts its own), and puts it back after, also if
/// `work` unwinds.
pub fn scope<R>(token: &Cancel, work: impl FnOnce() -> R) -> R {
    let previous = CURRENT.with(|c| c.borrow_mut().replace(token.clone()));
    WATCHED.with(|w| w.set(true));
    let _restore = Restore(previous);
    work()
}

/// Runs `work` with no token, so that a checkpoint in it never stops it: for the part of a job
/// that must finish once it has begun (writing the files of a package).
pub fn uninterruptible<R>(work: impl FnOnce() -> R) -> R {
    let previous = CURRENT.with(|c| c.borrow_mut().take());
    WATCHED.with(|w| w.set(false));
    let _restore = Restore(previous);
    work()
}

/// Whether the thread's token has been cancelled, for a loop that can stop cleanly and
/// without unwinding.
#[inline]
pub fn is_cancelled() -> bool {
    WATCHED.with(Cell::get)
        && CURRENT.with(|c| c.borrow().as_ref().is_some_and(Cancel::is_cancelled))
}

/// A place where a call may be stopped: ends it with [`Cancelled`] if the thread's token is
/// cancelled, else does nothing. Put it in a loop at a grain of a millisecond or so; it is no
/// cost to put one in each pass of a loop of that size. The token counts it
/// ([`Cancel::checkpoints`]).
#[inline]
pub fn checkpoint() {
    if WATCHED.with(Cell::get) && CURRENT.with(|c| c.borrow().as_ref().is_some_and(Cancel::reach)) {
        resume_unwind(Box::new(Cancelled));
    }
}

/// Runs `work` and gives its result, or [`Cancelled`] if it ended in a checkpoint. A panic of
/// any other kind is not caught: it unwinds on from here.
pub fn catch<R>(work: impl FnOnce() -> R) -> Result<R, Cancelled> {
    catch_unwind(AssertUnwindSafe(work)).map_err(|payload| {
        if payload.is::<Cancelled>() {
            Cancelled
        } else {
            resume_unwind(payload)
        }
    })
}

/// Whether a panic's payload is a cancellation, for code that catches panics itself and must
/// not take a cancellation for a bug.
pub fn is_cancellation(payload: &(dyn std::any::Any + Send)) -> bool {
    payload.is::<Cancelled>()
}

/// How far a call has got through a unit of work that it can count as it goes: `done` of
/// `total` `unit`s. `total` is `None` when it is not known; nothing is estimated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    /// What is counted, in the plural: `parts chosen`.
    pub unit: &'static str,
    pub done: u64,
    pub total: Option<u64>,
    /// What the step has found so far, as a sentence, when the count alone does not say it
    /// ([`report_detail`]).
    pub detail: Option<String>,
}

type Sink = Rc<dyn Fn(&Work)>;

/// Tells `sink` what [`report`] is told on this thread while `work` runs.
pub fn reporting<R>(sink: Rc<dyn Fn(&Work)>, work: impl FnOnce() -> R) -> R {
    struct Put(Option<Sink>);
    impl Drop for Put {
        fn drop(&mut self) {
            let previous = self.0.take();
            SINK.with(|s| *s.borrow_mut() = previous);
        }
    }
    let previous = SINK.with(|s| s.borrow_mut().replace(sink));
    let _put = Put(previous);
    work()
}

/// Says how far the call has got. A call reports only what it counts and what grows: at most
/// once for each step of the count.
pub fn report(unit: &'static str, done: u64, total: Option<u64>) {
    tell(|| Work {
        unit,
        done,
        total,
        detail: None,
    });
}

/// [`report`], with what the step has found so far: a sentence a person reads. The sentence
/// is made only when a sink listens.
pub fn report_detail(
    unit: &'static str,
    done: u64,
    total: Option<u64>,
    detail: impl FnOnce() -> String,
) {
    tell(|| Work {
        unit,
        done,
        total,
        detail: Some(detail()),
    });
}

/// Whether a sink listens to this thread's [`report`]s: for a call that would read a clock or
/// count its work only to report it.
pub fn listening() -> bool {
    SINK.with(|s| s.borrow().is_some())
}

fn tell(work: impl FnOnce() -> Work) {
    SINK.with(|s| {
        // The sink is cloned out so that it may itself call `report` or `reporting`.
        let sink = s.borrow().clone();
        if let Some(sink) = sink {
            sink(&work());
        }
    });
}

/// The wall clock a stage that stops on a count of its work is guarded by, unless told
/// otherwise: an hour. It only guards against a hang: a stage that reaches it gives no result
/// and says it hung, as a fault to report. The router (`netsmith_router::DEFAULT_HANG_GUARD`)
/// and the placer ([`Limit::hang_guard`]) share it. An hour is five times the eleven minutes a
/// debug build takes to spend the router's whole default budget, so a slow or busy machine
/// does not meet it and only a hang does (ADR 0151, ADR 0152).
pub const DEFAULT_HANG_GUARD: Duration = Duration::from_secs(60 * 60);

/// How many units are spent between two reads of the clock of a hang guard: a read is some
/// tens of nanoseconds, a unit of the placer some microseconds.
const GUARD_EVERY: u64 = 1024;

/// How much a call may do before it ends with what it has: a count of units of its work, the
/// same on every machine, and a wall clock that only guards against a hang.
/// `Limit::default()` is no limit and no guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Limit {
    /// The units of work the call may spend ([`spend`]); `None` is no limit.
    pub work: Option<u64>,
    /// Past this the call stops and [`hung`] is true: a fault, never a result. `None` is no
    /// guard.
    pub hang_guard: Option<Duration>,
}

impl Limit {
    /// Whether it limits anything.
    pub fn is_none(&self) -> bool {
        self.work.is_none() && self.hang_guard.is_none()
    }
}

impl std::fmt::Display for Limit {
    /// `40000000 units`, `1 unit`, or `no limit`: the budget of work, not the guard.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.work {
            Some(1) => f.write_str("1 unit"),
            Some(n) => write!(f, "{n} units"),
            None => f.write_str("no limit"),
        }
    }
}

/// A [`Limit`] being spent.
struct Running {
    work: Option<u64>,
    used: Cell<u64>,
    /// Whether a unit was asked for and refused: the call stopped short.
    refused: Cell<bool>,
    guard: Option<Instant>,
    hung: Cell<bool>,
}

/// Runs `work` with `limit` as the thread's: [`spend`] in it counts against the limit. It
/// replaces the limit of an enclosing call while it runs and puts it back after, also if
/// `work` unwinds. The hang guard is counted from here.
pub fn limited<R>(limit: Limit, work: impl FnOnce() -> R) -> R {
    struct Put(Option<Running>);
    impl Drop for Put {
        fn drop(&mut self) {
            let previous = self.0.take();
            LIMIT.with(|l| *l.borrow_mut() = previous);
        }
    }
    let running = (!limit.is_none()).then(|| Running {
        work: limit.work,
        used: Cell::new(0),
        refused: Cell::new(false),
        guard: limit.hang_guard.map(|t| Instant::now() + t),
        hung: Cell::new(false),
    });
    let previous = LIMIT.with(|l| std::mem::replace(&mut *l.borrow_mut(), running));
    let _put = Put(previous);
    work()
}

/// Spends one unit of the thread's limit: true when it may be done, false (and nothing
/// counted) when none is left or the hang guard has passed; the caller then ends with what it
/// has. Always true with no limit. A run that needs exactly its budget is not stopped: only a
/// unit past it is refused.
pub fn spend() -> bool {
    LIMIT.with(|l| {
        let l = l.borrow();
        let Some(r) = l.as_ref() else {
            return true;
        };
        if r.hung.get() || r.work.is_some_and(|n| r.used.get() >= n) {
            r.refused.set(true);
            return false;
        }
        let used = r.used.get() + 1;
        r.used.set(used);
        if used % GUARD_EVERY == 0 && r.guard.is_some_and(|g| Instant::now() >= g) {
            r.hung.set(true);
            r.refused.set(true);
            return false;
        }
        true
    })
}

/// Whether the thread's limit has nothing left: every unit is spent, or the hang guard has
/// passed. False with no limit. A call asks it before it begins another try, and begins none
/// when it is true.
pub fn spent() -> bool {
    LIMIT.with(|l| {
        l.borrow()
            .as_ref()
            .is_some_and(|r| r.hung.get() || r.work.is_some_and(|n| r.used.get() >= n))
    })
}

/// Whether a unit was refused under the thread's limit: the call stopped short of what it
/// would have done (also when it hung). False with no limit.
pub fn ran_out() -> bool {
    LIMIT.with(|l| l.borrow().as_ref().is_some_and(|r| r.refused.get()))
}

/// Whether the hang guard of the thread's limit has passed: the call hung, and what it has is
/// no result. False with no limit or no guard.
pub fn hung() -> bool {
    LIMIT.with(|l| l.borrow().as_ref().is_some_and(|r| r.hung.get()))
}

/// How many units have been spent under the thread's limit, 0 with none.
pub fn work_spent() -> u64 {
    LIMIT.with(|l| l.borrow().as_ref().map_or(0, |r| r.used.get()))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn a_checkpoint_outside_any_scope_does_nothing() {
        checkpoint();
        assert!(!is_cancelled());
    }

    #[test]
    fn a_checkpoint_in_a_scope_stops_the_call_once_the_token_is_cancelled() {
        let token = Cancel::new();
        let mut passes = 0;
        let result = catch(|| {
            scope(&token, || {
                loop {
                    checkpoint();
                    passes += 1;
                    if passes == 4 {
                        token.cancel();
                    }
                }
            })
        });
        assert_eq!(result, Err(Cancelled));
        assert_eq!(
            passes, 4,
            "the pass that cancelled finished, the next stopped"
        );
        assert!(
            !is_cancelled(),
            "the token of the scope is not the thread's any more"
        );
    }

    #[test]
    fn the_token_counts_the_checkpoints_reached_and_a_token_at_a_checkpoint_stops_there() {
        let token = Cancel::new();
        scope(&token, || (0..7).for_each(|_| checkpoint()));
        assert_eq!(token.checkpoints(), 7);
        // Outside a scope, and in an uninterruptible part, nothing is counted.
        checkpoint();
        scope(&token, || uninterruptible(checkpoint));
        assert_eq!(token.checkpoints(), 7);

        let token = Cancel::at_checkpoint(3);
        let passes = Cell::new(0);
        let result = catch(|| {
            scope(&token, || {
                loop {
                    checkpoint();
                    passes.set(passes.get() + 1);
                }
            })
        });
        assert_eq!(result, Err(Cancelled));
        assert_eq!(passes.get(), 2, "the third checkpoint stops the call");
        assert_eq!(token.checkpoints(), 3);

        // A token cancelled before the call stops it at its first checkpoint.
        let token = Cancel::new();
        token.cancel();
        assert_eq!(catch(|| scope(&token, checkpoint)), Err(Cancelled));
        assert_eq!(token.checkpoints(), 1);
    }

    #[test]
    fn a_token_that_is_not_cancelled_changes_nothing() {
        let token = Cancel::new();
        let result = catch(|| scope(&token, || (0..1000).inspect(|_| checkpoint()).sum::<u32>()));
        assert_eq!(result, Ok(499_500));
    }

    #[test]
    fn a_real_panic_is_not_taken_for_a_cancellation() {
        let caught = std::panic::catch_unwind(|| {
            // Keep the test's output quiet: the hook is not what is tested.
            let _ = catch(|| -> () { panic!("a bug") });
        });
        let payload = caught.expect_err("the panic goes on up");
        assert!(!is_cancellation(&*payload));
        assert_eq!(payload.downcast_ref::<&str>(), Some(&"a bug"));
    }

    #[test]
    fn a_cancellation_does_not_run_the_panic_hook() {
        // `resume_unwind` is silent; this is what the editor relies on to print nothing.
        let hook_ran = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&hook_ran);
        let previous = std::panic::take_hook();
        // Only this thread's panics count: the other tests run beside this one and may panic.
        let mine = std::thread::current().id();
        std::panic::set_hook(Box::new(move |_| {
            if std::thread::current().id() == mine {
                seen.store(true, Ordering::SeqCst);
            }
        }));
        let token = Cancel::new();
        token.cancel();
        let result = catch(|| scope(&token, checkpoint));
        std::panic::set_hook(previous);
        assert_eq!(result, Err(Cancelled));
        assert!(!hook_ran.load(Ordering::SeqCst));
    }

    #[test]
    fn a_scope_puts_the_enclosing_token_back_also_when_it_unwinds() {
        let outer = Cancel::new();
        let inner = Cancel::new();
        inner.cancel();
        scope(&outer, || {
            assert!(catch(|| scope(&inner, checkpoint)).is_err());
            // Back in the outer scope, whose token is not cancelled.
            checkpoint();
            outer.cancel();
            assert!(is_cancelled());
        });
        assert!(!is_cancelled());
    }

    #[test]
    fn an_uninterruptible_part_is_not_stopped_and_the_token_comes_back() {
        let token = Cancel::new();
        token.cancel();
        let result = catch(|| {
            scope(&token, || {
                uninterruptible(|| {
                    checkpoint();
                    assert!(!is_cancelled());
                });
                checkpoint();
            })
        });
        assert_eq!(
            result,
            Err(Cancelled),
            "the checkpoint after it still stops"
        );
    }

    #[test]
    fn the_token_of_one_thread_does_not_stop_another() {
        let token = Cancel::new();
        token.cancel();
        scope(&token, || {
            std::thread::spawn(|| {
                checkpoint();
                assert!(!is_cancelled());
            })
            .join()
            .unwrap();
        });
    }

    #[test]
    fn a_limit_of_work_refuses_the_unit_past_it_and_only_inside_it() {
        assert!(spend() && !spent());
        let limit = Limit {
            work: Some(2),
            hang_guard: None,
        };
        limited(limit, || {
            assert!(!spent());
            assert!(spend());
            assert!(!spent());
            assert!(spend());
            // Exactly the budget: nothing was refused, but nothing is left.
            assert!(spent() && !ran_out());
            assert!(!spend(), "the unit past the budget is refused");
            assert!(ran_out() && !hung());
            assert_eq!(work_spent(), 2);
            // An inner limit replaces it while it runs.
            limited(Limit::default(), || {
                assert!(!spent());
                assert!(spend());
            });
            assert!(spent());
            assert_eq!(work_spent(), 2);
        });
        assert!(!spent() && !ran_out());
        assert!(spend());
        assert_eq!(work_spent(), 0);
    }

    #[test]
    fn a_hang_guard_that_has_passed_stops_the_call_and_says_it_hung() {
        let limit = Limit {
            work: None,
            hang_guard: Some(Duration::ZERO),
        };
        limited(limit, || {
            // The clock is read every `GUARD_EVERY` units, so the call stops at a counted unit.
            for _ in 1..GUARD_EVERY {
                assert!(spend());
            }
            assert!(!spend());
            assert!(hung() && spent() && ran_out());
            assert_eq!(work_spent(), GUARD_EVERY);
        });
        assert_eq!(
            Limit {
                work: Some(40_000_000),
                hang_guard: Some(DEFAULT_HANG_GUARD)
            }
            .to_string(),
            "40000000 units"
        );
        assert_eq!(Limit::default().to_string(), "no limit");
    }

    #[test]
    fn work_is_reported_to_the_sink_of_the_thread_and_only_while_it_runs() {
        let heard = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&heard);
        report("parts chosen", 0, Some(1));
        reporting(
            Rc::new(move |w: &Work| sink.borrow_mut().push((w.unit, w.done, w.total))),
            || {
                report("parts chosen", 1, Some(3));
                report("rails settled", 2, None);
                report_detail("placer runs", 1, None, || "placed".to_string());
            },
        );
        report("parts chosen", 3, Some(3));
        assert_eq!(
            *heard.borrow(),
            [
                ("parts chosen", 1, Some(3)),
                ("rails settled", 2, None),
                ("placer runs", 1, None)
            ]
        );
    }
}
