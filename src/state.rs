//! Simple state machine for the run lifecycle.

use crate::models::AppState;
use parking_lot::Mutex;

pub struct StateMachine {
    state: Mutex<AppState>,
}

impl Default for StateMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl StateMachine {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(AppState::Idle),
        }
    }

    fn allowed(from: AppState) -> &'static [AppState] {
        match from {
            AppState::Idle => &[AppState::Starting],
            AppState::Starting => &[AppState::Running, AppState::Error],
            AppState::Running => &[AppState::Stopping, AppState::Recovering, AppState::Error],
            AppState::Stopping => &[AppState::Stopped, AppState::Error],
            AppState::Stopped => &[AppState::Idle],
            AppState::Error => &[AppState::Idle],
            AppState::Recovering => &[AppState::Running, AppState::Error],
        }
    }

    pub fn state(&self) -> AppState {
        *self.state.lock()
    }

    pub fn transition(&self, target: AppState) -> bool {
        let mut state = self.state.lock();
        if Self::allowed(*state).contains(&target) {
            *state = target;
            true
        } else {
            false
        }
    }

    pub fn force(&self, target: AppState) {
        *self.state.lock() = target;
    }

    pub fn is_running(&self) -> bool {
        self.state() == AppState::Running
    }

    pub fn reset(&self) {
        self.force(AppState::Idle);
    }
}
