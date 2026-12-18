use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The most recent problems of the panel, shared by every thread
/// A clone of the log is another handle to the same list
/// When the list is full the oldest problem is dropped
#[derive(Clone)]
pub struct Log {
    entries: Arc<Mutex<VecDeque<Stored>>>,
    capacity: usize,
}

struct Stored {
    at: Instant,
    message: String,
}

/// One problem, as the log tile shows it
#[derive(Clone, Debug, PartialEq)]
pub struct LogEntry {
    /// How long ago it happened
    pub age: Duration,
    pub message: String,
}

impl Log {
    /// `capacity` is how many problems are kept, at least one
    pub fn new(capacity: usize) -> Log {
        let capacity = capacity.max(1);

        Log {
            entries: Arc::new(Mutex::new(VecDeque::with_capacity(capacity))),
            capacity,
        }
    }

    /// Adds a problem, and prints it to stderr too, so the journal of the service still has it
    pub fn error(&self, message: impl Into<String>) {
        let message = message.into();
        eprintln!("{message}");

        // a thread that panicked while holding the list leaves it as it was, which is fine to keep using
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        if entries.len() == self.capacity {
            entries.pop_front();
        }
        entries.push_back(Stored {
            at: Instant::now(),
            message,
        });
    }

    /// The most recent problems, the newest first, at most `count`
    pub fn latest(&self, count: usize) -> Vec<LogEntry> {
        self.latest_at(count, Instant::now())
    }

    /// Like `latest`, with the time that the ages are counted to
    pub fn latest_at(&self, count: usize, now: Instant) -> Vec<LogEntry> {
        let entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        entries
            .iter()
            .rev()
            .take(count)
            .map(|stored| LogEntry {
                age: now.saturating_duration_since(stored.at),
                message: stored.message.clone(),
            })
            .collect()
    }
}

/// Writes the failures of the data sources and of what the tiles ask for to the log
/// A source that keeps failing the same way is logged once, not at every poll
/// When it answers again and fails later, that is logged again
pub struct FailureLog {
    log: Log,
    // the name of each tile, a failure says which tile it belongs to
    tile_labels: Vec<String>,
    // the last failure of each source, for its value and for its history
    last_failures: HashMap<(usize, FailureKind), String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum FailureKind {
    Value,
    History,
}

impl FailureLog {
    /// `tile_labels` has the name of each tile, in the order of the tiles
    pub fn new(log: Log, tile_labels: Vec<String>) -> FailureLog {
        FailureLog {
            log,
            tile_labels,
            last_failures: HashMap::new(),
        }
    }

    /// The log the failures go to
    pub fn log(&self) -> &Log {
        &self.log
    }

    /// The name of a tile, `None` for a number that is not a tile
    pub fn tile_label(&self, tile_index: usize) -> Option<&str> {
        self.tile_labels.get(tile_index).map(String::as_str)
    }

    /// Writes a problem of a tile to the log, with the name of the tile in front
    /// A message that already starts with the name of the tile, like "Garage: no data", is left as it is
    pub fn report(&self, tile_index: usize, message: &str) {
        let name = self.name_of(tile_index);

        if starts_with_name(message, &name) {
            self.log.error(message);
        } else {
            self.log.error(format!("{name}: {message}"));
        }
    }

    /// Notes what the source of a tile answered about its value
    /// Gives true when this added a line to the log
    pub fn record_value<T>(&mut self, tile_index: usize, result: &Result<T, String>) -> bool {
        self.record(tile_index, FailureKind::Value, result)
    }

    /// Notes what the source of a tile answered about its history, see `record_value`
    pub fn record_history<T>(&mut self, tile_index: usize, result: &Result<T, String>) -> bool {
        self.record(tile_index, FailureKind::History, result)
    }

    /// Notes how switching a tile finished, a failure is always logged, a tap is not a poll
    /// Gives true when this added a line to the log
    pub fn record_toggle<T>(&self, tile_index: usize, result: &Result<T, String>) -> bool {
        self.record_action(tile_index, "toggle failed", result)
    }

    /// Notes how setting the target of a thermostat finished, see `record_toggle`
    pub fn record_target<T>(&self, tile_index: usize, result: &Result<T, String>) -> bool {
        self.record_action(tile_index, "setting the target failed", result)
    }

    fn record_action<T>(&self, tile_index: usize, what: &str, result: &Result<T, String>) -> bool {
        match result {
            Ok(_) => false,
            Err(message) => {
                self.report(tile_index, &format!("{what}: {message}"));
                true
            }
        }
    }

    fn record<T>(
        &mut self,
        tile_index: usize,
        kind: FailureKind,
        result: &Result<T, String>,
    ) -> bool {
        let key = (tile_index, kind);

        let message = match result {
            Ok(_) => {
                self.last_failures.remove(&key);
                return false;
            }
            Err(message) => message,
        };

        if self.last_failures.get(&key) == Some(message) {
            return false;
        }
        self.last_failures.insert(key, message.clone());

        match kind {
            FailureKind::Value => self.report(tile_index, message),
            FailureKind::History => {
                // the name goes in front of the whole line, so it is not kept inside the message
                let name = self.name_of(tile_index);
                let detail = message
                    .strip_prefix(&format!("{name}: "))
                    .unwrap_or(message);

                self.report(tile_index, &format!("history: {detail}"));
            }
        }
        true
    }

    fn name_of(&self, tile_index: usize) -> String {
        match self.tile_labels.get(tile_index) {
            Some(label) => label.clone(),
            None => format!("tile {}", tile_index + 1),
        }
    }
}

// Whether a message begins with the name, as a word of its own, like "Garage: no data" or "Garage is 5"
// "Garage" does not start "Garagedoor failed", that is another word
fn starts_with_name(message: &str, name: &str) -> bool {
    match message.strip_prefix(name) {
        Some(rest) => rest.starts_with(':') || rest.starts_with(' '),
        None => false,
    }
}
