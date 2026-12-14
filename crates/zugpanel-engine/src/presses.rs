use crate::{Tile, toggle_tile_at};

/// Follows a finger from going down to coming up
///
/// A toggle only fires when the finger comes up on the tile it went down on, sliding off cancels it
#[derive(Default)]
pub struct Presses {
    // the tile the finger went down on, None when it is not on a toggle
    pressed_tile: Option<usize>,
}

impl Presses {
    /// A finger went down, a toggle under it is drawn pressed
    pub fn press(&mut self, tiles: &mut [Tile], x: f32, y: f32) {
        self.clear_pressed(tiles);

        if let Some(tile_index) = toggle_tile_at(tiles, x, y) {
            if let Some(tile) = tiles.get_mut(tile_index) {
                tile.set_pressed(true);
            }
            self.pressed_tile = Some(tile_index);
        }
    }

    /// The finger came up
    ///
    /// Gives the toggle that has to be sent, when the finger came up on the tile it went down on
    /// and that tile is not already waiting for an answer
    pub fn release(&mut self, tiles: &mut [Tile], x: f32, y: f32) -> Option<usize> {
        let pressed_tile = self.pressed_tile;
        self.clear_pressed(tiles);

        let tile_index = pressed_tile?;
        if toggle_tile_at(tiles, x, y) != Some(tile_index) {
            return None;
        }

        let started = tiles.get_mut(tile_index)?.start_toggle();
        started.then_some(tile_index)
    }

    fn clear_pressed(&mut self, tiles: &mut [Tile]) {
        if let Some(tile_index) = self.pressed_tile.take()
            && let Some(tile) = tiles.get_mut(tile_index)
        {
            tile.set_pressed(false);
        }
    }
}
