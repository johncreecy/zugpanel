/// Decides when a changed config file should be loaded
///
/// It only decides, reading the file and loading it is for the caller
/// A file that is being written is seen half done, so a change has to stay the same
/// for two looks in a row before it is acted on
/// A file that failed to load is left alone until it changes again
pub struct ConfigWatch {
    loaded: String,
    waiting_to_settle: Option<String>,
    failed: Option<String>,
}

/// What to do after a look at the file
#[derive(Debug, PartialEq, Eq)]
pub enum WatchAction {
    /// The file is as it was, or still changing
    Nothing,
    /// The file changed and has settled, try to load it
    Reload,
}

impl ConfigWatch {
    /// `loaded_fingerprint` is the fingerprint of the config this panel is running
    pub fn new(loaded_fingerprint: String) -> ConfigWatch {
        ConfigWatch {
            loaded: loaded_fingerprint,
            waiting_to_settle: None,
            failed: None,
        }
    }

    /// Call this with the fingerprint of the file each time it is looked at
    pub fn look(&mut self, fingerprint: &str) -> WatchAction {
        if fingerprint == self.loaded {
            self.waiting_to_settle = None;
            self.failed = None;
            return WatchAction::Nothing;
        }

        // the same bad file is not tried again and again
        if self.failed.as_deref() == Some(fingerprint) {
            return WatchAction::Nothing;
        }

        if self.waiting_to_settle.as_deref() == Some(fingerprint) {
            return WatchAction::Reload;
        }

        self.waiting_to_settle = Some(fingerprint.to_string());
        WatchAction::Nothing
    }

    /// Call this when loading the file with this fingerprint did not work
    pub fn load_failed(&mut self, fingerprint: &str) {
        self.waiting_to_settle = None;
        self.failed = Some(fingerprint.to_string());
    }

    /// True while the last file that was tried did not load
    pub fn last_load_failed(&self) -> bool {
        self.failed.is_some()
    }
}
