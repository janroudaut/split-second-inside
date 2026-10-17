//! The eight game states and the state loop of `0x558760`.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GameState {
    Bootup,
    Intro,
    FrontendLoad,
    FrontendRun,
    LoadDemo,
    InGameLoad,
    InGameMovie,
    InGameRun,
}

use GameState::*;

impl GameState {
    /// Successors referenced by each state's Update [inf, docs/review/03 §3]. `None` = unknown [?]:
    /// `InGameMovie` references no successor.
    pub fn successors(self) -> Option<&'static [GameState]> {
        Some(match self {
            Bootup => &[Intro, FrontendLoad],
            Intro => &[FrontendLoad, LoadDemo],
            FrontendLoad => &[FrontendRun],
            FrontendRun => &[InGameLoad, FrontendLoad, InGameMovie],
            LoadDemo => &[InGameLoad],
            InGameLoad => &[InGameMovie, InGameRun],
            InGameRun => &[FrontendLoad, InGameLoad, InGameMovie],
            InGameMovie => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateEvent {
    Enter(GameState),
    Exit(GameState),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BadTransition {
    pub from: GameState,
    pub to: GameState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StateMachine {
    current: GameState,
}

impl StateMachine {
    /// Starts in `Bootup` and emits its *Enter*.
    pub fn new(on: &mut impl FnMut(StateEvent)) -> Self {
        on(StateEvent::Enter(Bootup));
        Self { current: Bootup }
    }

    pub fn current(&self) -> GameState {
        self.current
    }

    /// One *Run*: the state loop keeps the state while *Run* returns it, else emits Exit then Enter.
    /// How a state designates its successor is [?]; modelled as the value returned by `run`.
    pub fn run(&mut self, run: impl FnOnce(GameState) -> GameState, on: &mut impl FnMut(StateEvent)) -> Result<(), BadTransition> {
        let next = run(self.current);
        if next == self.current {
            return Ok(());
        }
        if self.current.successors().is_some_and(|s| !s.contains(&next)) {
            return Err(BadTransition { from: self.current, to: next });
        }
        on(StateEvent::Exit(self.current));
        self.current = next;
        on(StateEvent::Enter(next));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documented_edges() {
        let n: usize = [Bootup, Intro, FrontendLoad, FrontendRun, LoadDemo, InGameLoad, InGameMovie, InGameRun]
            .iter()
            .map(|s| s.successors().map_or(0, <[_]>::len))
            .sum();
        assert_eq!(n, 14);
    }

    #[test]
    fn transitions_emit_exit_then_enter() {
        let mut ev = vec![];
        let mut m = StateMachine::new(&mut |e| ev.push(e));
        m.run(|s| s, &mut |e| ev.push(e)).unwrap();
        m.run(|_| FrontendLoad, &mut |e| ev.push(e)).unwrap();
        assert_eq!(ev, [StateEvent::Enter(Bootup), StateEvent::Exit(Bootup), StateEvent::Enter(FrontendLoad)]);
    }

    #[test]
    fn undocumented_edge_rejected_and_state_kept() {
        let mut m = StateMachine::new(&mut |_| {});
        assert_eq!(m.run(|_| InGameRun, &mut |_| {}), Err(BadTransition { from: Bootup, to: InGameRun }));
        assert_eq!(m.current(), Bootup);
    }

    #[test]
    fn movie_successor_unknown_accepts_any() {
        let mut m = StateMachine { current: InGameMovie };
        assert!(m.run(|_| InGameRun, &mut |_| {}).is_ok());
    }
}
