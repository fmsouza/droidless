use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use droidless_core::{
    Child, Command, DevtoolsPipe, Output, ProcessRunner, Result, check_run_streams,
    check_spawn_streams, start_error,
};

/// What a scripted `run` does before it answers, such as writing the files a tool would write.
type Effect = Box<dyn Fn(&Command) -> std::io::Result<()> + Send + Sync>;

/// A queued answer and the effect that goes with it.
struct Scripted {
    output: Output,
    effect: Option<Effect>,
}

impl std::fmt::Debug for Scripted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Scripted")
            .field("output", &self.output)
            .field("effect", &self.effect.is_some())
            .finish()
    }
}

/// A process runner that answers from a queue and records every command it was given.
///
/// It refuses the streams the real runner refuses. `run` takes the next queued output. `spawn` returns a child at once whose `wait` takes the
/// status of the next queued output; [`killed`](Self::killed) counts its `kill` calls.
/// `spawn_with_devtools_pipe` returns such a child and the next pipe queued with
/// [`then_piped`](Self::then_piped). `spawn_watched` spawns as `spawn` does, and
/// [`watched`](Self::watched) names the programs it was given.
#[derive(Debug, Default)]
pub struct ScriptedProcessRunner {
    outputs: Arc<Mutex<VecDeque<Scripted>>>,
    pipes: Mutex<VecDeque<DevtoolsPipe>>,
    ran: Mutex<Vec<Command>>,
    watched: Mutex<Vec<String>>,
    killed: Arc<AtomicUsize>,
}

impl ScriptedProcessRunner {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues the output for the next run, or the status for the next wait, that has none
    /// queued before it.
    #[must_use]
    pub fn then(self, output: Output) -> Self {
        self.push(Scripted {
            output,
            effect: None,
        })
    }

    /// As [`then`](Self::then), and `run` calls `effect` with the command before it answers; an
    /// error from it is the error of the run. A spawned child's wait does not call it.
    #[must_use]
    pub fn then_doing(self, output: Output, effect: Effect) -> Self {
        self.push(Scripted {
            output,
            effect: Some(effect),
        })
    }

    /// Queues the pipe the next `spawn_with_devtools_pipe` returns with its child.
    #[must_use]
    pub fn then_piped(self, pipe: DevtoolsPipe) -> Self {
        self.pipes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(pipe);
        self
    }

    /// A spawned child, whose statuses come from the queue of outputs.
    fn child(&self, command: &Command) -> ScriptedChild {
        ScriptedChild {
            program: command.program.clone(),
            outputs: Arc::clone(&self.outputs),
            killed: Arc::clone(&self.killed),
            status: None,
        }
    }

    fn push(self, scripted: Scripted) -> Self {
        self.outputs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(scripted);
        self
    }

    #[must_use]
    pub fn ran(&self) -> Vec<Command> {
        self.ran
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The programs `spawn_watched` started, in order.
    #[must_use]
    pub fn watched(&self) -> Vec<String> {
        self.watched
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// How many times a spawned child was killed.
    #[must_use]
    pub fn killed(&self) -> usize {
        self.killed.load(Ordering::SeqCst)
    }

    fn record(&self, command: &Command) {
        self.ran
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(command.clone());
    }
}

fn next(outputs: &Mutex<VecDeque<Scripted>>) -> Option<Scripted> {
    outputs
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .pop_front()
}

impl ProcessRunner for ScriptedProcessRunner {
    fn run(&self, command: &Command) -> Result<Output> {
        check_run_streams(command)?;
        self.record(command);
        let scripted = next(&self.outputs)
            .ok_or_else(|| start_error(&command.program, "no scripted output left"))?;
        if let Some(effect) = &scripted.effect {
            effect(command).map_err(|e| start_error(&command.program, &e.to_string()))?;
        }
        Ok(scripted.output)
    }

    fn spawn(&self, command: &Command) -> Result<Box<dyn Child>> {
        check_spawn_streams(command)?;
        self.record(command);
        Ok(Box::new(self.child(command)))
    }

    fn spawn_watched(&self, command: &Command) -> Result<Box<dyn Child>> {
        let child = self.spawn(command)?;
        self.watched
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(command.program.clone());
        Ok(child)
    }

    fn spawn_with_devtools_pipe(
        &self,
        command: &Command,
    ) -> Result<(Box<dyn Child>, DevtoolsPipe)> {
        check_spawn_streams(command)?;
        self.record(command);
        let pipe = self
            .pipes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .ok_or_else(|| start_error(&command.program, "no scripted pipe left"))?;
        Ok((Box::new(self.child(command)), pipe))
    }
}

/// A spawned child of a [`ScriptedProcessRunner`]. Its id is always 1.
#[derive(Debug)]
struct ScriptedChild {
    program: String,
    outputs: Arc<Mutex<VecDeque<Scripted>>>,
    killed: Arc<AtomicUsize>,
    status: Option<i32>,
}

impl Child for ScriptedChild {
    fn id(&self) -> u32 {
        1
    }

    /// The first wait takes the next queued status; later waits give the same one.
    fn wait(&mut self) -> Result<i32> {
        if let Some(status) = self.status {
            return Ok(status);
        }
        let status = next(&self.outputs)
            .ok_or_else(|| start_error(&self.program, "no scripted status left"))?
            .output
            .status;
        self.status = Some(status);
        Ok(status)
    }

    /// As `wait`, but `None` when no status is queued: the child still runs.
    fn try_wait(&mut self) -> Result<Option<i32>> {
        if self.status.is_none() {
            self.status = next(&self.outputs).map(|scripted| scripted.output.status);
        }
        Ok(self.status)
    }

    fn kill(&mut self) -> Result<()> {
        self.killed.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

#[cfg(test)]
#[path = "process_test.rs"]
mod tests;
