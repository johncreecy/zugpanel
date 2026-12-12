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
    pub fn value_text(&self) -> String {
        match &self.unit {
            Some(unit) => format!("{:.1} {unit}", self.value),
            None => format!("{:.1}", self.value),
        }
    }
}

/// Current value metric
pub trait CurrentValueSource: Send {
    fn current_value(&self) -> Result<Reading, String>;
}
pub fn poll_data_sources(
    source: Box<dyn CurrentValueSource>,
    interval: Duration,
) -> Receiver<Result<Reading, String>> {
    let (sender, receiver) = mpsc::channel();

    thread::spawn(move || poll_until_receiver_is_dropped(source, interval, sender));

    receiver
}

fn poll_until_receiver_is_dropped(
    source: Box<dyn CurrentValueSource>,
    interval: Duration,
    sender: Sender<Result<Reading, String>>,
) {
    loop {
        let result = source.current_value();

        // send fails only when the receiver was dropped
        let nobody_is_listening = sender.send(result).is_err();
        if nobody_is_listening {
            return;
        }

        thread::sleep(interval);
    }
}
