use zugpanel_data::TileRequest;

use crate::widgets::Button;
use crate::{Screen, Tile, climate_button_at, toggle_tile_at};

// What a finger went down on
#[derive(Clone, Copy, PartialEq)]
enum Target {
    // a tab of the nav bar
    Tab(usize),
    // a toggle, by its place in the list of all tiles
    Toggle(usize),
    // a button of a thermostat, by the place of the thermostat in the list of all tiles
    ClimateButton(usize, Button),
}

/// Follows a finger from going down to coming up
///
/// A tab, a toggle or a button only acts when the finger comes up on the one it went down on, sliding off cancels it
#[derive(Default)]
pub struct Presses {
    // what the finger went down on, None when it is not on anything that acts
    target: Option<Target>,
}

impl Presses {
    /// A finger went down, a tab, toggle or button under it is drawn pressed
    pub fn press(&mut self, screen: &mut Screen, tiles: &mut [Tile], x: f32, y: f32) {
        self.clear_pressed(screen, tiles);
        let (x, y) = screen.to_layout(x, y);

        if let Some(tab) = screen.tab_at(x, y) {
            screen.set_pressed_tab(Some(tab));
            self.target = Some(Target::Tab(tab));
            return;
        }

        if let Some(tile_index) = toggle_tile_at(screen, tiles, x, y) {
            if let Some(tile) = tiles.get_mut(tile_index) {
                tile.set_pressed(true);
            }
            self.target = Some(Target::Toggle(tile_index));
            return;
        }

        if let Some((tile_index, button)) = climate_button_at(screen, tiles, x, y) {
            if let Some(tile) = tiles.get_mut(tile_index) {
                tile.set_pressed_button(Some(button));
            }
            self.target = Some(Target::ClimateButton(tile_index, button));
        }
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
            Target::ClimateButton(tile_index, button) => {
                if climate_button_at(screen, tiles, x, y) != Some((tile_index, button)) {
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
            None => {}
        }
    }
}
