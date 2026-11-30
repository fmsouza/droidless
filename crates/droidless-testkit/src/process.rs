use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use droidless_core::{Command, Output, ProcessRunner, Result, start_error};

/// A process runner that answers from a queue and records every command it was given.
#[derive(Debug, Default)]
pub struct ScriptedProcessRunner {
    outputs: Mutex<VecDeque<Output>>,
    ran: Mutex<Vec<Command>>,
}

impl ScriptedProcessRunner {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues the output for the next run that has none queued before it.
    #[must_use]
    pub fn then(self, output: Output) -> Self {
        self.outputs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(output);
        self
    }

    #[must_use]
    pub fn ran(&self) -> Vec<Command> {
        self.ran
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl ProcessRunner for ScriptedProcessRunner {
    fn run(&self, command: &Command) -> Result<Output> {
        self.ran
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(command.clone());
        let next = self
            .outputs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front();
        next.ok_or_else(|| start_error(&command.program, "no scripted output left"))
    }
}

#[cfg(test)]
#[path = "process_test.rs"]
mod tests;
