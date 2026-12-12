use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

/// One current value
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub label: String,
    pub value: f64,
    pub unit: Option<String>,
}

impl Reading {
    /// The value as shown on screen
    pub fn value_text(&self) -> String {
        match &self.unit {
            Some(unit) => format!("{:.1} {unit}", self.value),
            None => format!("{:.1}", self.value),
        }
    }
}

/// Anything that can report one current value
pub trait CurrentValueSource: Send {
    fn current_value(&self) -> Result<Reading, String>;
}

/// A new result from one source, tagged with which source sent it
pub struct SourceUpdate {
    pub source_index: usize,
    pub result: Result<Reading, String>,
}

/// Asks every source for its value each interval, one background thread per source
pub fn poll_data_sources(
    sources: Vec<Box<dyn CurrentValueSource>>,
    interval: Duration,
) -> Receiver<SourceUpdate> {
    let (sender, receiver) = mpsc::channel();

    for (source_index, source) in sources.into_iter().enumerate() {
        let sender_for_source = sender.clone();

        thread::spawn(move || {
            poll_until_receiver_is_dropped(source_index, source, interval, sender_for_source)
        });
    }

    receiver
}

fn poll_until_receiver_is_dropped(
    source_index: usize,
    source: Box<dyn CurrentValueSource>,
    interval: Duration,
    sender: Sender<SourceUpdate>,
) {
    loop {
        let result = source.current_value();

        // send fails only when the receiver was dropped
        let nobody_is_listening = sender
            .send(SourceUpdate {
                source_index,
                result,
            })
            .is_err();
        if nobody_is_listening {
            return;
        }

        thread::sleep(interval);
    }
}
