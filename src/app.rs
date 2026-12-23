//! Glue between keys, `calc-core`, the PDDB and the screen.

use calc_core::{Action, Calculator, LoadError, Saved};
use precursor_appkit::keys::Key;
use precursor_appkit::pump::Pump;
use precursor_appkit::rng::Trng;
use precursor_appkit::screen::Screen;
use precursor_appkit::store::Store;

/// PDDB dictionary and key. Same names as the original app so old settings load.
pub const DICT: &str = "calc.settings";
const KEY: &str = "state";
/// Where a damaged save is put, so that nothing is thrown away.
const DAMAGED: &str = "state.damaged";
/// What changed is saved after one to two of these without a key.
pub const PAUSE_MS: usize = 2_500;

pub struct App {
    screen: Screen,
    store: Store,
    /// For dice. If it is out of reach they always start in the same place.
    trng: Option<Trng>,
    calc: Calculator,
    /// What is on flash, so we only write when something changed.
    last_saved: Saved,
    /// Saved data couldn't be used; don't overwrite it until the user says so.
    read_only: bool,
    status: String,
    /// Runs from a key until the state is saved.
    pump: Option<Pump>,
    /// A key came since the last tick.
    busy: bool,
    /// Moments since a running program was last drawn.
    undrawn: u32,
}

impl App {
    pub fn new(screen: Screen, store: Store, trng: Option<Trng>) -> Self {
        let calc = Calculator::new();
        let last_saved = calc.to_saved();
        let mut app = Self { screen, store, trng, calc, last_saved, read_only: false, status: String::new(), pump: None, busy: false, undrawn: 0 };
        app.reload();
        app.draw();
        app
    }

    pub fn screen(&self) -> &Screen { &self.screen }

    /// (Re)load from the PDDB. Called at start and when the set of open bases
    /// changes, so state from a just-locked basis doesn't linger.
    pub fn reload(&mut self) {
        self.calc = Calculator::new();
        let word = || self.trng.as_ref().and_then(|t| t.try_u32().ok()).unwrap_or(0x2027) as u64;
        self.calc.shake(word() << 32 | word());
        self.read_only = false;
        self.status.clear();
        match self.store.load::<Saved>(KEY) {
            Ok(Some(saved)) => match self.calc.load(saved) {
                Ok(()) => {}
                Err(LoadError::NewerVersion(v)) => {
                    log::warn!("saved state version {} is newer than this app", v);
                    self.read_only = true;
                    self.status = "Saved data is from a newer version; not saving".into();
                }
            },
            Ok(None) => {}
            Err(e) => {
                log::error!("couldn't load saved state: {:?}", e);
                // Keep the bytes and carry on with a clean tape. Without a copy
                // the old ones stay where they are and nothing is saved.
                // Bytes that couldn't be read at all may be fine: leave them.
                let kept = match self.store.read_bytes(KEY) {
                    Ok(Some(bytes)) if e.kind() == std::io::ErrorKind::InvalidData => self.store.write_bytes(DAMAGED, &bytes).is_ok(),
                    _ => false,
                };
                self.read_only = !kept;
                self.status = if kept { "The saved tape was damaged. A copy was kept." } else { "Can't read the saved tape. F3 w starts a new one." }.into();
            }
        }
        self.last_saved = self.calc.to_saved();
    }

    pub fn attach_pump(&mut self, pump: Pump) { self.pump = Some(pump); }

    /// Save once a whole tick has gone by without a key. True if that left something to say.
    pub fn tick(&mut self) -> bool {
        if self.playing() {
            self.calc.play();
            // Working comes first: a program is drawn six times a second.
            self.undrawn += 1;
            if !self.playing() || self.undrawn as usize * self.calc.moment() >= 160 {
                self.undrawn = 0;
                return true;
            }
            return false;
        }
        if core::mem::take(&mut self.busy) {
            return false;
        }
        self.save();
        !self.status.is_empty()
    }

    /// Write state if it changed since the last save.
    pub fn save(&mut self) {
        if let Some(p) = &self.pump {
            p.stop();
        }
        if self.read_only {
            return;
        }
        let now = self.calc.to_saved();
        if now == self.last_saved {
            return;
        }
        match self.store.save(KEY, &now) {
            Ok(()) => {
                self.last_saved = now;
                self.status.clear();
            }
            Err(e) => {
                log::error!("save failed: {:?}", e);
                self.status = "Save failed".into();
            }
        }
    }

    pub fn on_key(&mut self, key: Key) -> Action {
        let was = self.playing();
        let action = self.calc.on_key(key);
        // A program may never come back: what was written is safe first.
        if !was && self.playing() && matches!(self.calc.view(), calc_core::calculator::View::Programs(_)) {
            self.save();
        }
        self.busy = true;
        if let Some(p) = &self.pump {
            p.set_interval(self.interval_ms());
            p.run();
        }
        if self.calc.take_overwrite_request() && self.read_only {
            self.read_only = false;
            self.last_saved = Saved::default(); // force the next save
            self.status = "Saved data will be overwritten".into();
        }
        action
    }

    pub fn on_foreground(&mut self) {
        self.screen.refresh_size();
        self.draw();
    }

    /// Until the next tick.
    pub fn interval_ms(&self) -> usize { if self.playing() { self.calc.moment() } else { PAUSE_MS } }

    pub fn playing(&self) -> bool { self.calc.playing() }

    pub fn draw(&self) { crate::ui::draw(&self.screen, &self.calc, &self.status); }
}
