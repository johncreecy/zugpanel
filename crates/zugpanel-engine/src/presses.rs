use zugpanel_data::TileRequest;

use crate::widgets::Button;
use crate::{Screen, Tile, sleep_tile_at, talk_tile_at, target_button_at, toggle_tile_at};

// What a finger went down on
#[derive(Clone, Copy, PartialEq)]
enum Target {
    // a tab of the nav bar
    Tab(usize),
    // a toggle, by its place in the list of all tiles
    Toggle(usize),
    // a button of a thermostat, by the place of the thermostat in the list of all tiles
    ClimateButton(usize, Button),
    // a sleep tile, by its place in the list of all tiles
    Sleep(usize),
    // an intercom tile, by its place in the list of all tiles
    Talk(usize),
    // the tap that woke the screen, its coming up does nothing
    Woke,
}

/// Follows a finger from going down to coming up
///
/// A tab, a toggle or a button only acts when the finger comes up on the one it went down on, sliding off cancels it
/// An intercom tile talks for as long as the finger is down, and stops when it comes up wherever it is
/// The talking goes on for the hold over after that, so a finger the touch screen loses for a moment does not cut it
#[derive(Default)]
pub struct Presses {
    // what the finger went down on, None when it is not on anything that acts
    target: Option<Target>,
}

impl Presses {
    /// A finger went down, a tab, toggle or button under it is drawn pressed
    /// Gives what has to be sent when the finger went down on an intercom tile, to start talking
    /// A finger that never came up on an intercom tile, because the touch screen lost it, ends that talking here
    pub fn press(
        &mut self,
        screen: &mut Screen,
        tiles: &mut [Tile],
        x: f32,
        y: f32,
    ) -> Option<TileRequest> {
        let talking_tile = match self.target {
            Some(Target::Talk(tile_index)) => Some(tile_index),
            _ => None,
        };

        let request = self.press_on(screen, tiles, x, y);
        match (request, talking_tile) {
            (None, Some(tile_index)) => Some(TileRequest::StopTalking { tile_index }),
            // the new talking replaces the old one, so no stop is sent for the old tile and nothing
            // would ever clear it, it is drawn as not talking here
            (
                Some(TileRequest::StartTalking {
                    tile_index: new_index,
                }),
                Some(old_index),
            ) if new_index != old_index => {
                if let Some(old_tile) = tiles.get_mut(old_index) {
                    old_tile.set_pressed(false);
                }
                request
            }
            _ => request,
        }
    }

    /// Whether a finger is down on the intercom tile now
    pub fn is_on_talk_tile(&self, tile_index: usize) -> bool {
        self.target == Some(Target::Talk(tile_index))
    }

    fn press_on(
        &mut self,
        screen: &mut Screen,
        tiles: &mut [Tile],
        x: f32,
        y: f32,
    ) -> Option<TileRequest> {
        self.clear_pressed(screen, tiles);

        // a tap on a sleeping screen only wakes it, whatever is under the finger is not touched
        if screen.is_asleep() {
            screen.wake();
            self.target = Some(Target::Woke);
            return None;
        }

        // a tap on the buzz screen or the intercom screen does nothing, the tiles under it are not shown and must not be pressed
        if screen.is_covered() {
            self.target = Some(Target::Woke);
            return None;
        }

        let (x, y) = screen.to_layout(x, y);

        if let Some(tab) = screen.tab_at(x, y) {
            screen.set_pressed_tab(Some(tab));
            self.target = Some(Target::Tab(tab));
            return None;
        }

        if let Some(tile_index) = toggle_tile_at(screen, tiles, x, y) {
            if let Some(tile) = tiles.get_mut(tile_index) {
                tile.set_pressed(true);
            }
            self.target = Some(Target::Toggle(tile_index));
            return None;
        }

        if let Some(tile_index) = sleep_tile_at(screen, tiles, x, y) {
            self.target = Some(Target::Sleep(tile_index));
            return None;
        }

        if let Some(tile_index) = talk_tile_at(screen, tiles, x, y) {
            if let Some(tile) = tiles.get_mut(tile_index) {
                tile.set_pressed(true);
            }
            self.target = Some(Target::Talk(tile_index));
            return Some(TileRequest::StartTalking { tile_index });
        }

        if let Some((tile_index, button)) = target_button_at(screen, tiles, x, y) {
            if let Some(tile) = tiles.get_mut(tile_index) {
                tile.set_pressed_button(Some(button));
            }
            self.target = Some(Target::ClimateButton(tile_index, button));
        }

        None
    }

    /// The finger came up
    ///
    /// On a tab it came down on, that page is shown
    /// Gives what has to be sent to a data source, when the finger came up on the toggle or button it went down on
    /// A toggle that is already waiting for an answer gives nothing
    /// A button that moves the target shows the new target at once, and gives it to be sent
    pub fn release(
        &mut self,
        screen: &mut Screen,
        tiles: &mut [Tile],
        x: f32,
        y: f32,
    ) -> Option<TileRequest> {
        let target = self.target;
        self.clear_pressed(screen, tiles);
        let (x, y) = screen.to_layout(x, y);

        match target? {
            Target::Tab(tab) => {
                if screen.tab_at(x, y) == Some(tab) {
                    screen.show_page(tab);
                }
                None
            }
            Target::Toggle(tile_index) => {
                if toggle_tile_at(screen, tiles, x, y) != Some(tile_index) {
                    return None;
                }

                let started = tiles.get_mut(tile_index)?.start_toggle();
                started.then_some(TileRequest::Toggle { tile_index })
            }
            Target::Sleep(tile_index) => {
                if sleep_tile_at(screen, tiles, x, y) == Some(tile_index) {
                    screen.sleep();
                }
                None
            }
            Target::Woke => None,
            // the finger may have slid off the tile, the talking ends all the same
            Target::Talk(tile_index) => Some(TileRequest::StopTalking { tile_index }),
            Target::ClimateButton(tile_index, button) => {
                if target_button_at(screen, tiles, x, y) != Some((tile_index, button)) {
                    return None;
                }

                let target = tiles.get_mut(tile_index)?.step_target(button)?;
                Some(TileRequest::SetTarget { tile_index, target })
            }
        }
    }

    fn clear_pressed(&mut self, screen: &mut Screen, tiles: &mut [Tile]) {
        match self.target.take() {
            Some(Target::Tab(_)) => screen.set_pressed_tab(None),
            Some(Target::Toggle(tile_index)) => {
                if let Some(tile) = tiles.get_mut(tile_index) {
                    tile.set_pressed(false);
                }
            }
            Some(Target::ClimateButton(tile_index, _)) => {
                if let Some(tile) = tiles.get_mut(tile_index) {
                    tile.set_pressed_button(None);
                }
            }
            // an intercom tile stays pressed until its talking has ended, IntercomTalkEnded clears it
            Some(Target::Sleep(_) | Target::Woke | Target::Talk(_)) | None => {}
        }
    }
}
