//! One piece of work with the model at a time. A new sentence waits for the turn before it, and for every tick: what the
//! user has ticked is carried out right after the running turn, never behind the next one.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

#[derive(Default)]
pub(super) struct Gate {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    busy: bool,
    ticks: usize,
}

/// Lets nobody else work until it is dropped, also by a panic (the app threw an exception).
pub(super) struct Pass<'a>(&'a Gate);

/// A tick that is on its way: until it is dropped no turn starts.
pub(super) struct Tick<'a>(&'a Gate);

impl Gate {
    fn state(&self) -> MutexGuard<'_, State> {
        // two plain values, never left half changed when a thread panics
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for the running work and for every tick.
    pub fn enter(&self) -> Pass<'_> {
        self.enter_when(|s| !s.busy && s.ticks == 0)
    }

    /// Announces a tick, before anybody looks at whether it counts. Never waits.
    pub fn announce(&self) -> Tick<'_> {
        self.state().ticks += 1;
        Tick(self)
    }

    fn enter_when(&self, free: impl Fn(&State) -> bool) -> Pass<'_> {
        let mut state = self.changed.wait_while(self.state(), |s| !free(s)).unwrap_or_else(PoisonError::into_inner);
        state.busy = true;
        Pass(self)
    }
}

impl<'a> Tick<'a> {
    /// Waits for the running work only.
    pub fn enter(&self) -> Pass<'a> {
        self.0.enter_when(|s| !s.busy)
    }
}

impl Drop for Pass<'_> {
    fn drop(&mut self) {
        self.0.state().busy = false;
        self.0.changed.notify_all();
    }
}

impl Drop for Tick<'_> {
    fn drop(&mut self) {
        self.0.state().ticks -= 1;
        self.0.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn a_tick_goes_before_a_turn_that_waited_longer() {
        let gate = &Gate::default();
        let running = gate.enter();
        let (order, came) = channel();
        thread::scope(|scope| {
            let (turn, tick) = (order.clone(), order);
            scope.spawn(move || {
                let _pass = gate.enter();
                turn.send("turn").unwrap();
            });
            thread::sleep(Duration::from_millis(20));
            let ticked = gate.announce();
            scope.spawn(move || {
                let _pass = ticked.enter();
                tick.send("tick").unwrap();
                // the turn would have the time to overtake
                thread::sleep(Duration::from_millis(20));
                drop(ticked);
            });
            drop(running);
        });
        assert_eq!(came.iter().collect::<Vec<_>>(), ["tick", "turn"]);
    }

    #[test]
    fn work_that_panics_leaves_the_gate_open() {
        let gate = Gate::default();
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let ticked = gate.announce();
            let _pass = ticked.enter();
            panic!("the app threw an exception");
        }));
        assert!(caught.is_err());
        drop(gate.enter());
    }
}
