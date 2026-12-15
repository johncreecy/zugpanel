use crate::{Screen, Tile, toggle_tile_at};

// What a finger went down on
#[derive(Clone, Copy, PartialEq)]
enum Target {
    // a tab of the nav bar
    Tab(usize),
    // a toggle, by its place in the list of all tiles
    Toggle(usize),
}

/// Follows a finger from going down to coming up
///
/// A tab or a toggle only acts when the finger comes up on the one it went down on, sliding off cancels it
#[derive(Default)]
pub struct Presses {
    // what the finger went down on, None when it is not on a tab or a toggle
    target: Option<Target>,
}

impl Presses {
    /// A finger went down, a tab or toggle under it is drawn pressed
    pub fn press(&mut self, screen: &mut Screen, tiles: &mut [Tile], x: f32, y: f32) {
        self.clear_pressed(screen, tiles);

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
        }
    }

    /// The finger came up
    ///
    /// On a tab it came down on, that page is shown
    /// Gives the toggle that has to be sent, when the finger came up on the toggle it went down on
    /// and that toggle is not already waiting for an answer
    pub fn release(
        &mut self,
        screen: &mut Screen,
        tiles: &mut [Tile],
        x: f32,
        y: f32,
    ) -> Option<usize> {
        let target = self.target;
        self.clear_pressed(screen, tiles);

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
                started.then_some(tile_index)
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
            None => {}
        }
    }
}
