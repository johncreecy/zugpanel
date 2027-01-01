use std::time::Duration;

use tiny_skia::Rect;

use crate::{Tile, View};

// layout of the tiles on the screen
const SCREEN_MARGIN: f32 = 32.0;
const TILE_GAP: f32 = 32.0;
// the size a tile is made for, a grid is shown as small as this needs and its tiles are stretched to the room there is
const TILE_WIDTH: f32 = 440.0;
const TILE_HEIGHT: f32 = 300.0;

// the nav bar across the top, every tab has the same width
pub(crate) const NAV_BAR_HEIGHT: f32 = 72.0;
// the width of a tab, tabs share the width of the screen when there are too many to fit at this width
pub(crate) const TAB_WIDTH: f32 = 220.0;
// the room at the right end of the nav bar for the arrow that counts down to the next page
const NEXT_PAGE_INDICATOR_WIDTH: f32 = 110.0;
// the size of the screen until it is known, a tap can come before the first frame
const DEFAULT_SCREEN_WIDTH: f32 = 1024.0;
const DEFAULT_SCREEN_HEIGHT: f32 = 768.0;

// when the layout leaves the columns or the rows open the screen picks them
// it starts from a grid of 2 by 2, which every screen should be able to show, and looks for a bigger one
const REFERENCE_COLUMNS: usize = 2;
const REFERENCE_ROWS: usize = 2;
const MOST_PICKED_COLUMNS: usize = 8;
const MOST_PICKED_ROWS: usize = 6;
// a bigger grid is only picked when its tiles are not made smaller than this, 1.0 is the full size
// a screen that has to make the reference grid smaller than this is not asked to make it any smaller
const COMFORTABLE_SCALE: f32 = 0.9;
// two scales this close are the same, so a grid that fits exactly is not turned down by a rounding
const SCALE_TOLERANCE: f32 = 0.0001;

/// How many tiles are shown, and how much the layout is made smaller to fit them
#[derive(Clone, Copy, Debug, PartialEq)]
struct Grid {
    columns: usize,
    rows: usize,
    scale: f32,
}

/// What is on the screen: the tiles in a grid, and a nav bar across the top when there are pages
///
/// The tiles are laid out in the layout space, where a tile is made for 440 by 300
/// A screen that fits the grid at that size shows the layout space as it is
/// A smaller screen shows the layout space made smaller, so everything keeps its shape and fits
/// The tiles share all the room that is left, so a screen that is wider than the grid needs has wider tiles
/// Positions on the screen are turned into positions in the layout space by `to_layout`
///
/// The grid is the columns and the rows of tiles, what the layout leaves open is picked to fit the screen
pub struct Screen {
    // what the layout asked for, `None` is left to the screen
    columns_setting: Option<usize>,
    rows_setting: Option<usize>,
    grid: Grid,
    // the size of the real screen in pixels
    width: f32,
    height: f32,
    page_names: Option<Vec<String>>,
    active_page: usize,
    pressed_tab: Option<usize>,
    // how long until the next page is shown, `None` when the pages do not rotate
    next_page_in: Option<Duration>,
    // a sleeping screen is drawn black, the next tap wakes it
    asleep: bool,
    // the name of the panel that is buzzing this one, drawn over everything while it buzzes
    buzzed_by: Option<String>,
    // the name of the panel that is talking to this one, drawn over everything while it talks
    talking_from: Option<String>,
}

impl Screen {
    /// `columns` is how many tiles go side by side before a new row starts, the rows are picked to fit
    /// `page_names` are the tabs of the nav bar, `None` for no pages and no nav bar
    pub fn new(columns: usize, page_names: Option<Vec<String>>) -> Self {
        Self::with_grid(Some(columns), None, page_names)
    }

    /// Like `new`, with the rows as well, and `None` for the screen to pick
    /// A number of 0 is taken as 1
    pub fn with_grid(
        columns: Option<usize>,
        rows: Option<usize>,
        page_names: Option<Vec<String>>,
    ) -> Self {
        let mut screen = Self {
            columns_setting: columns.map(|columns| columns.max(1)),
            rows_setting: rows.map(|rows| rows.max(1)),
            grid: Grid {
                columns: 1,
                rows: 1,
                scale: 1.0,
            },
            width: DEFAULT_SCREEN_WIDTH,
            height: DEFAULT_SCREEN_HEIGHT,
            page_names,
            active_page: 0,
            pressed_tab: None,
            next_page_in: None,
            asleep: false,
            buzzed_by: None,
            talking_from: None,
        };
        screen.arrange();

        screen
    }

    /// Tells the screen how big it is in pixels
    /// Does nothing for a size that is not a real size
    pub fn set_size(&mut self, width: f32, height: f32) {
        let is_real = |size: f32| size.is_finite() && size > 0.0;

        if is_real(width) && is_real(height) {
            self.width = width;
            self.height = height;
            self.arrange();
        }
    }

    // picks the grid for the size of the screen
    fn arrange(&mut self) {
        let top_of_tiles = self.top_of_tiles();
        let screen_size = (self.width, self.height);

        self.grid = pick_grid(
            screen_size,
            top_of_tiles,
            self.columns_setting,
            self.rows_setting,
        );
    }

    /// How many columns and rows of tiles are shown
    pub fn grid(&self) -> (usize, usize) {
        (self.grid.columns, self.grid.rows)
    }

    /// How much the layout is made smaller to fit the screen, 1.0 when the screen is big enough
    pub fn scale(&self) -> f32 {
        self.grid.scale
    }

    /// The size of the layout space in pixels, the screen divided by the scale
    pub fn layout_size(&self) -> (f32, f32) {
        let scale = self.scale();

        (self.width / scale, self.height / scale)
    }

    /// Turns a position on the screen into a position in the layout space
    pub fn to_layout(&self, x: f32, y: f32) -> (f32, f32) {
        let scale = self.scale();

        (x / scale, y / scale)
    }

    /// How wide each tab is, the usual width unless that would take more than the layout is wide
    pub(crate) fn tab_width(&self) -> f32 {
        let tab_count = self.page_names.as_ref().map_or(0, Vec::len);
        if tab_count == 0 {
            return TAB_WIDTH;
        }

        let (layout_width, _) = self.layout_size();
        let room_for_tabs = layout_width - self.indicator_width();

        TAB_WIDTH.min(room_for_tabs / tab_count as f32)
    }

    /// Tells the screen how long it is until the next page is shown, `None` when the pages do not rotate
    /// While there is a time, the nav bar has an arrow with the seconds at its right end, and the tabs leave room for it
    pub fn set_next_page_in(&mut self, time_left: Option<Duration>) {
        self.next_page_in = time_left;
    }

    // The whole seconds until the next page, a part of a second counts as a second
    // so the number is never 0 before the page has changed
    pub(crate) fn seconds_to_next_page(&self) -> Option<u64> {
        let time_left = self.next_page_in?;
        let part_of_a_second = u64::from(time_left.subsec_nanos() > 0);

        Some(time_left.as_secs() + part_of_a_second)
    }

    // How much of the nav bar the indicator takes, nothing when it is not shown
    fn indicator_width(&self) -> f32 {
        if self.next_page_in.is_some() {
            NEXT_PAGE_INDICATOR_WIDTH
        } else {
            0.0
        }
    }

    /// Where the arrow with the seconds is, at the right end of the nav bar
    /// There is none for a screen with no nav bar or with pages that do not rotate
    pub(crate) fn next_page_indicator_rect(&self) -> Option<Rect> {
        self.page_names.as_ref()?;
        self.next_page_in?;

        let (layout_width, _) = self.layout_size();

        Rect::from_xywh(
            layout_width - NEXT_PAGE_INDICATOR_WIDTH,
            0.0,
            NEXT_PAGE_INDICATOR_WIDTH,
            NAV_BAR_HEIGHT,
        )
    }

    /// Whether the tile is on the page that is shown
    pub fn shows(&self, tile: &Tile) -> bool {
        tile.page == self.active_page
    }

    /// Whether a log tile is on the page that is shown, a new problem is then something to see
    pub fn shows_log(&self, tiles: &[Tile]) -> bool {
        tiles.iter().any(|tile| tile.is_log() && self.shows(tile))
    }

    /// Whether a tile that is shown is animating, so the screen has to be redrawn often
    /// A tile on another page animates out of sight, and does not count
    pub fn has_animation(&self, tiles: &[Tile]) -> bool {
        visible_tiles(tiles, self.active_page).any(|(_, _, tile)| tile.is_animating())
    }

    /// Whether the screen is asleep, it is drawn black
    pub fn is_asleep(&self) -> bool {
        self.asleep
    }

    pub fn sleep(&mut self) {
        self.asleep = true;
    }

    pub fn wake(&mut self) {
        self.asleep = false;
    }

    /// Who is buzzing this panel, `None` when nobody is, while somebody is the screen shows only that
    pub fn buzzed_by(&self) -> Option<&str> {
        self.buzzed_by.as_deref()
    }

    /// Tells the screen who buzzes it, or that the buzzing is over, gives true when that changes what is shown
    pub fn set_buzzed_by(&mut self, name: Option<String>) -> bool {
        let changed = self.buzzed_by != name;
        self.buzzed_by = name;
        changed
    }

    /// Who is talking to this panel over the intercom, `None` when nobody is, while somebody is the screen shows only that
    /// A buzz comes first, it is shown when both are set
    pub fn talking_from(&self) -> Option<&str> {
        self.talking_from.as_deref()
    }

    /// Tells the screen who talks to it, or that the talking is over, gives true when that changes what is shown
    pub fn set_talking_from(&mut self, name: Option<String>) -> bool {
        let changed = self.talking_from != name;
        self.talking_from = name;
        changed
    }

    /// Is another panel buzzing or talking to this one, so the screen shows that and nothing else
    pub fn is_covered(&self) -> bool {
        self.buzzed_by.is_some() || self.talking_from.is_some()
    }

    /// The names of the pages, `None` when there is no nav bar
    pub fn page_names(&self) -> Option<&[String]> {
        self.page_names.as_deref()
    }

    /// The page that is shown, the first one at the start
    pub fn active_page(&self) -> usize {
        self.active_page
    }

    /// Shows another page, a page that does not exist is ignored
    pub fn show_page(&mut self, page: usize) {
        let page_count = self.page_names.as_ref().map_or(1, Vec::len);

        if page < page_count {
            self.active_page = page;
        }
    }

    /// Shows the page after the one that is shown, the first page comes after the last
    /// A screen with no pages stays as it is
    pub fn show_next_page(&mut self) {
        let page_count = self.page_names.as_ref().map_or(1, Vec::len);

        self.active_page = (self.active_page + 1) % page_count;
    }

    pub(crate) fn pressed_tab(&self) -> Option<usize> {
        self.pressed_tab
    }

    pub(crate) fn set_pressed_tab(&mut self, tab: Option<usize>) {
        self.pressed_tab = tab;
    }

    // tiles start below the nav bar, when there is one
    fn top_of_tiles(&self) -> f32 {
        if self.page_names.is_some() {
            NAV_BAR_HEIGHT + SCREEN_MARGIN
        } else {
            SCREEN_MARGIN
        }
    }

    /// Where a tile is, with the position it was given by `placed_tiles`
    /// Tiles fill a row from the left, then continue on the next row
    /// A tile that spans the row is as wide as all the columns together
    /// Gives `None` for a tile that is past the last row, it is not shown
    pub(crate) fn tile_view_for(&self, position: usize, tile: &Tile) -> Option<View> {
        let columns_spanned = if tile.spans_row() {
            self.grid.columns
        } else {
            1
        };

        // a tile that fills the rest of the page goes down from its row to the last one
        let rows_spanned = if tile.fills_rest_of_page() {
            let row = position / self.grid.columns.max(1);
            self.grid.rows.saturating_sub(row).max(1)
        } else {
            1
        };

        self.view_spanning(position, columns_spanned, rows_spanned)
    }

    /// The tiles on the page that is shown, each with its place in the list of all tiles and its position
    /// Like `visible_tiles`, but a tile that spans the row starts a row of its own and takes all of it
    pub(crate) fn placed_tiles<'a>(
        &self,
        tiles: &'a [Tile],
    ) -> impl Iterator<Item = (usize, usize, &'a Tile)> {
        placed_tiles(tiles, self.active_page, self.grid.columns, self.grid.rows)
    }

    // The view of a tile that starts at a position, is this many columns wide and this many rows tall
    fn view_spanning(
        &self,
        position: usize,
        columns_spanned: usize,
        rows_spanned: usize,
    ) -> Option<View> {
        if position >= self.grid.columns * self.grid.rows {
            return None;
        }

        let column = position % self.grid.columns;
        let row = position / self.grid.columns;

        let (tile_width, tile_height) = self.tile_size();
        let left = SCREEN_MARGIN + column as f32 * (tile_width + TILE_GAP);
        let top = self.top_of_tiles() + row as f32 * (tile_height + TILE_GAP);

        // the gaps between the columns it covers are part of the tile
        let width = tile_width * columns_spanned as f32
            + TILE_GAP * columns_spanned.saturating_sub(1) as f32;
        // and the gaps between the rows
        let height =
            tile_height * rows_spanned as f32 + TILE_GAP * rows_spanned.saturating_sub(1) as f32;

        Some(View {
            background: Rect::from_xywh(left, top, width, height)?,
        })
    }

    // How big a tile is, the tiles of the grid share the room the layout has
    // The scale is picked so that this is at least the size the tiles are made for
    fn tile_size(&self) -> (f32, f32) {
        let (layout_width, layout_height) = self.layout_size();
        let columns = self.grid.columns as f32;
        let rows = self.grid.rows as f32;

        let room_for_columns = layout_width - 2.0 * SCREEN_MARGIN - (columns - 1.0) * TILE_GAP;
        let room_for_rows =
            layout_height - self.top_of_tiles() - SCREEN_MARGIN - (rows - 1.0) * TILE_GAP;

        // a screen that is far too small gets tiles that are tiny, not tiles that are not there
        (
            (room_for_columns / columns).max(1.0),
            (room_for_rows / rows).max(1.0),
        )
    }

    /// Where a tab of the nav bar is
    pub(crate) fn tab_rect(&self, tab: usize) -> Option<Rect> {
        let tab_count = self.page_names.as_ref()?.len();
        if tab >= tab_count {
            return None;
        }

        let tab_width = self.tab_width();

        Rect::from_xywh(tab as f32 * tab_width, 0.0, tab_width, NAV_BAR_HEIGHT)
    }

    /// The tab under a position, if the position is on one
    pub(crate) fn tab_at(&self, x: f32, y: f32) -> Option<usize> {
        let tab_count = self.page_names.as_ref()?.len();

        if x < 0.0 || !(0.0..NAV_BAR_HEIGHT).contains(&y) {
            return None;
        }

        let tab = (x / self.tab_width()) as usize;
        (tab < tab_count).then_some(tab)
    }
}

// The size the layout needs for a grid, with the nav bar above it when there is one
fn size_of_grid(top_of_tiles: f32, columns: usize, rows: usize) -> (f32, f32) {
    let width = 2.0 * SCREEN_MARGIN + columns as f32 * TILE_WIDTH + (columns - 1) as f32 * TILE_GAP;
    let height =
        top_of_tiles + rows as f32 * TILE_HEIGHT + (rows - 1) as f32 * TILE_GAP + SCREEN_MARGIN;

    (width, height)
}

// How much a grid has to be made smaller to fit the screen, never bigger than it is
fn scale_for(screen_size: (f32, f32), top_of_tiles: f32, columns: usize, rows: usize) -> f32 {
    let (screen_width, screen_height) = screen_size;
    let (needed_width, needed_height) = size_of_grid(top_of_tiles, columns, rows);

    (screen_width / needed_width)
        .min(screen_height / needed_height)
        .min(1.0)
}

// Picks the grid for a screen
// With both given there is nothing to pick, the grid is made smaller if it does not fit
// Otherwise the grid with the most tiles wins, as long as its tiles are not made smaller than they are for the reference grid
// or than the comfortable scale, whichever is smaller. Of grids with as many tiles the one with the bigger tiles wins
fn pick_grid(
    screen_size: (f32, f32),
    top_of_tiles: f32,
    columns_setting: Option<usize>,
    rows_setting: Option<usize>,
) -> Grid {
    if let (Some(columns), Some(rows)) = (columns_setting, rows_setting) {
        let scale = scale_for(screen_size, top_of_tiles, columns, rows);
        return Grid {
            columns,
            rows,
            scale,
        };
    }

    let reference_columns = columns_setting.unwrap_or(REFERENCE_COLUMNS);
    let reference_rows = rows_setting.unwrap_or(REFERENCE_ROWS);
    let reference_scale = scale_for(screen_size, top_of_tiles, reference_columns, reference_rows);
    let lowest_scale = reference_scale.min(COMFORTABLE_SCALE) - SCALE_TOLERANCE;

    let mut best = Grid {
        columns: reference_columns,
        rows: reference_rows,
        scale: reference_scale,
    };

    let columns_to_try: Vec<usize> = match columns_setting {
        Some(columns) => vec![columns],
        None => (1..=MOST_PICKED_COLUMNS).collect(),
    };
    let rows_to_try: Vec<usize> = match rows_setting {
        Some(rows) => vec![rows],
        None => (1..=MOST_PICKED_ROWS).collect(),
    };

    for &columns in &columns_to_try {
        for &rows in &rows_to_try {
            let scale = scale_for(screen_size, top_of_tiles, columns, rows);
            if scale < lowest_scale {
                continue;
            }

            let tiles = columns * rows;
            let best_tiles = best.columns * best.rows;
            if tiles > best_tiles || (tiles == best_tiles && scale > best.scale) {
                best = Grid {
                    columns,
                    rows,
                    scale,
                };
            }
        }
    }

    best
}

/// The tiles on a page, each with its place in the list of all tiles and its position on the page
pub(crate) fn visible_tiles(
    tiles: &[Tile],
    page: usize,
) -> impl Iterator<Item = (usize, usize, &Tile)> {
    tiles
        .iter()
        .enumerate()
        .filter(move |(_, tile)| tile.page == page)
        .enumerate()
        .map(|(position, (index, tile))| (index, position, tile))
}

/// Like `visible_tiles`, but a tile that spans the row starts a row of its own and takes all of it
/// A tile that fills the rest of the page takes every row below its own too, so what comes after it has no place
/// The position of a tile is the number of the grid cell it starts in
pub(crate) fn placed_tiles(
    tiles: &[Tile],
    page: usize,
    columns: usize,
    rows: usize,
) -> impl Iterator<Item = (usize, usize, &Tile)> {
    let columns = columns.max(1);
    let cells_in_grid = columns * rows.max(1);
    let mut next_position: usize = 0;

    visible_tiles(tiles, page).map(move |(index, _, tile)| {
        if tile.spans_row() {
            // a row that is half full is left, the tile starts on the next one
            next_position = next_position.div_ceil(columns) * columns;
        }

        let position = next_position;
        next_position += if tile.fills_rest_of_page() {
            cells_in_grid.saturating_sub(position).max(columns)
        } else if tile.spans_row() {
            columns
        } else {
            1
        };

        (index, position, tile)
    })
}

/// The tiles of a page that start past the last cell of a grid, they are not drawn
/// The numbers are the places of the tiles in the list of all tiles
pub fn tiles_past_the_grid(tiles: &[Tile], page: usize, columns: usize, rows: usize) -> Vec<usize> {
    let cells_in_grid = columns.max(1) * rows.max(1);

    placed_tiles(tiles, page, columns, rows)
        .filter(|(_, position, _)| *position >= cells_in_grid)
        .map(|(index, _, _)| index)
        .collect()
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Widget;

    fn a_reading() -> zugpanel_data::Reading {
        zugpanel_data::Reading {
            label: String::from("light"),
            value: 1.0,
            unit: None,
            control: None,
        }
    }

    // the scale is a division, so it is compared to a small difference
    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 0.001,
            "{actual} is not {expected}"
        );
    }

    fn screen_of(columns: Option<usize>, rows: Option<usize>, width: f32, height: f32) -> Screen {
        let mut screen = Screen::with_grid(columns, rows, names(&["One", "Two"]));
        screen.set_size(width, height);
        screen
    }

    fn names(names: &[&str]) -> Option<Vec<String>> {
        Some(names.iter().map(|name| name.to_string()).collect())
    }

    fn view_of(screen: &Screen, position: usize) -> Rect {
        match screen.view_spanning(position, 1, 1) {
            Some(view) => view.background,
            None => panic!("no view for position {position}"),
        }
    }

    #[test]
    fn the_first_tile_is_at_the_margin_when_there_is_no_nav_bar() {
        let screen = Screen::new(2, None);

        let area = view_of(&screen, 0);

        assert_eq!((area.left(), area.top()), (32.0, 32.0));
    }

    #[test]
    fn tiles_start_below_the_nav_bar() {
        let screen = Screen::new(2, names(&["One"]));

        let area = view_of(&screen, 0);

        assert_eq!(area.top(), NAV_BAR_HEIGHT + 32.0);
    }

    #[test]
    fn tiles_fill_a_row_and_then_continue_on_the_next() {
        let screen = Screen::new(2, None);

        let first = view_of(&screen, 0);
        let second = view_of(&screen, 1);
        let third = view_of(&screen, 2);

        assert_eq!(second.top(), first.top());
        assert_eq!(second.left(), first.left() + first.width() + TILE_GAP);
        assert_eq!(third.left(), first.left());
        assert_eq!(third.top(), first.top() + first.height() + TILE_GAP);
    }

    #[test]
    fn the_tiles_share_the_whole_width_between_the_margins() {
        for (width, height) in [(1024.0, 768.0), (800.0, 480.0), (1920.0, 1080.0)] {
            let screen = screen_of(None, None, width, height);
            let (layout_width, _) = screen.layout_size();
            let (columns, _) = screen.grid();

            let last_in_the_row = view_of(&screen, columns - 1);

            assert_close(last_in_the_row.right(), layout_width - SCREEN_MARGIN);
        }
    }

    #[test]
    fn the_tiles_share_the_whole_height_between_the_margins() {
        for (width, height) in [(1024.0, 768.0), (800.0, 480.0), (1920.0, 1080.0)] {
            let screen = screen_of(None, None, width, height);
            let (_, layout_height) = screen.layout_size();
            let (columns, rows) = screen.grid();

            let last_in_the_column = view_of(&screen, columns * (rows - 1));

            assert_close(last_in_the_column.bottom(), layout_height - SCREEN_MARGIN);
        }
    }

    #[test]
    fn a_wider_screen_than_the_grid_needs_has_wider_tiles_not_a_blank_side() {
        // 800 by 480 is limited by its height, so the width left over goes to the tiles
        let screen = screen_of(None, None, 800.0, 480.0);

        let tile = view_of(&screen, 0);

        assert!(
            tile.width() > TILE_WIDTH + 100.0,
            "width was {}",
            tile.width()
        );
        assert_close(tile.height(), TILE_HEIGHT);
    }

    #[test]
    fn a_screen_that_fits_the_grid_exactly_has_tiles_of_the_size_they_are_made_for() {
        let screen = screen_of(Some(2), Some(2), 976.0, 768.0);

        let tile = view_of(&screen, 0);

        assert_close(tile.width(), TILE_WIDTH);
        assert_close(tile.height(), TILE_HEIGHT);
    }

    #[test]
    fn tiles_are_never_smaller_than_the_size_they_are_made_for_when_the_grid_is_made_smaller() {
        let screen = screen_of(Some(3), Some(2), 800.0, 480.0);

        let tile = view_of(&screen, 0);

        assert!(tile.width() >= TILE_WIDTH - 0.01);
        assert!(tile.height() >= TILE_HEIGHT - 0.01);
    }

    #[test]
    fn one_column_puts_every_tile_below_the_last() {
        let screen = Screen::new(1, None);

        let first = view_of(&screen, 0);
        let second = view_of(&screen, 1);

        assert_eq!(second.left(), first.left());
        assert!(second.top() > first.bottom());
    }

    #[test]
    fn zero_columns_is_treated_as_one() {
        let screen = Screen::new(0, None);

        assert_eq!(view_of(&screen, 1).left(), view_of(&screen, 0).left());
    }

    #[test]
    fn tabs_sit_side_by_side_from_the_left_edge() {
        let screen = Screen::new(2, names(&["One", "Two"]));

        let first = screen.tab_rect(0);
        let second = screen.tab_rect(1);

        assert_eq!(first.map(|rect| rect.left()), Some(0.0));
        assert_eq!(second.map(|rect| rect.left()), Some(TAB_WIDTH));
        assert_eq!(first.map(|rect| rect.height()), Some(NAV_BAR_HEIGHT));
    }

    #[test]
    fn a_tab_that_does_not_exist_has_no_place() {
        let screen = Screen::new(2, names(&["One"]));

        assert!(screen.tab_rect(1).is_none());
        assert!(Screen::new(2, None).tab_rect(0).is_none());
    }

    #[test]
    fn a_position_in_the_bar_finds_its_tab() {
        let screen = Screen::new(2, names(&["One", "Two", "Three"]));

        assert_eq!(screen.tab_at(10.0, 10.0), Some(0));
        assert_eq!(screen.tab_at(TAB_WIDTH - 1.0, 10.0), Some(0));
        assert_eq!(screen.tab_at(TAB_WIDTH, 10.0), Some(1));
        assert_eq!(screen.tab_at(TAB_WIDTH * 2.5, 70.0), Some(2));
    }

    #[test]
    fn tabs_keep_their_width_while_they_fit_the_screen() {
        let mut screen = Screen::new(2, names(&["1", "2", "3", "4"]));
        screen.set_size(1024.0, 768.0);

        assert_eq!(
            screen.tab_rect(3).map(|rect| rect.right()),
            Some(4.0 * TAB_WIDTH)
        );
    }

    #[test]
    fn tabs_that_would_not_fit_share_the_width_of_the_screen() {
        let mut screen = Screen::new(2, names(&["1", "2", "3", "4", "5", "6"]));
        screen.set_size(1020.0, 768.0);

        let last = screen.tab_rect(5);

        assert_eq!(last.map(|rect| rect.width()), Some(170.0));
        assert_eq!(last.map(|rect| rect.right()), Some(1020.0));
    }

    #[test]
    fn a_tap_finds_the_narrower_tabs() {
        let mut screen = Screen::new(2, names(&["1", "2", "3", "4", "5", "6"]));
        screen.set_size(1024.0, 768.0);

        assert_eq!(screen.tab_at(10.0, 10.0), Some(0));
        assert_eq!(screen.tab_at(175.0, 10.0), Some(1));
        assert_eq!(screen.tab_at(1010.0, 10.0), Some(5));
        // the layout ends here, so does the last tab
        assert_eq!(screen.tab_at(1030.0, 10.0), None);
    }

    #[test]
    fn a_wider_screen_spreads_the_tabs_over_its_width() {
        let mut screen = Screen::new(2, names(&["1", "2", "3", "4", "5", "6", "7", "8"]));
        screen.set_size(1920.0, 1080.0);

        assert_eq!(screen.tab_rect(0).map(|rect| rect.width()), Some(220.0));
        // eight tabs of 220 are 1760, they fit
        assert_eq!(screen.tab_rect(7).map(|rect| rect.right()), Some(1760.0));
    }

    #[test]
    fn a_wide_screen_is_not_made_smaller() {
        let mut screen = Screen::new(2, None);

        for width in [1024.0, 1280.0, 1920.0] {
            screen.set_size(width, 800.0);

            assert_eq!(screen.scale(), 1.0, "width {width}");
            assert_eq!(screen.layout_size(), (width, 800.0), "width {width}");
        }
    }

    #[test]
    fn a_small_screen_shows_the_layout_made_smaller_to_fit_two_rows() {
        let mut screen = Screen::new(2, None);
        screen.set_size(800.0, 480.0);

        // two rows of tiles need 696 in height, the screen has 480
        assert_eq!(screen.grid(), (2, 2));
        assert_close(screen.scale(), 480.0 / 696.0);
        assert_close(screen.layout_size().0, 1160.0);
        assert_close(screen.layout_size().1, 696.0);
    }

    #[test]
    fn a_position_on_a_small_screen_is_turned_into_a_layout_position() {
        let mut screen = Screen::new(2, None);
        // half of what a grid of 2 by 2 needs
        screen.set_size(488.0, 348.0);

        assert_eq!(screen.to_layout(100.0, 50.0), (200.0, 100.0));
    }

    #[test]
    fn a_position_on_a_wide_screen_is_the_layout_position() {
        let mut screen = Screen::new(2, None);
        screen.set_size(1920.0, 1080.0);

        assert_eq!(screen.to_layout(100.0, 50.0), (100.0, 50.0));
    }

    #[test]
    fn a_narrow_screen_keeps_the_tabs_at_their_width() {
        let mut screen = Screen::new(2, names(&["1", "2", "3", "4"]));
        screen.set_size(800.0, 480.0);

        // four tabs of 220 fit the width of the layout, which is made smaller as a whole
        assert_eq!(screen.tab_rect(3).map(|rect| rect.right()), Some(880.0));
    }

    #[test]
    fn a_narrow_screen_shares_the_layout_width_when_the_tabs_do_not_fit() {
        let mut screen = Screen::new(2, names(&["1", "2", "3", "4", "5", "6", "7"]));
        screen.set_size(800.0, 480.0);

        let last = screen.tab_rect(6);

        // seven tabs of 220 are more than that, so they share it
        // the layout is 1280 wide on this screen
        assert_eq!(last.map(|rect| rect.right().round()), Some(1280.0));
    }

    #[test]
    fn pages_that_do_not_rotate_have_no_indicator() {
        let mut screen = Screen::new(2, names(&["One", "Two"]));
        screen.set_size(1920.0, 1080.0);

        assert_eq!(screen.next_page_indicator_rect(), None);
        assert_eq!(screen.seconds_to_next_page(), None);
    }

    #[test]
    fn the_indicator_is_at_the_right_end_of_the_nav_bar() {
        let mut screen = Screen::new(2, names(&["One", "Two"]));
        screen.set_size(1920.0, 1080.0);
        screen.set_next_page_in(Some(Duration::from_secs(12)));

        let (layout_width, _) = screen.layout_size();
        let indicator = screen.next_page_indicator_rect();

        assert_eq!(indicator.map(|rect| rect.right()), Some(layout_width));
        assert_eq!(indicator.map(|rect| rect.top()), Some(0.0));
        assert_eq!(indicator.map(|rect| rect.height()), Some(NAV_BAR_HEIGHT));
    }

    #[test]
    fn a_screen_with_no_nav_bar_has_no_indicator() {
        let mut screen = Screen::new(2, None);
        screen.set_next_page_in(Some(Duration::from_secs(12)));

        assert_eq!(screen.next_page_indicator_rect(), None);
    }

    #[test]
    fn the_indicator_goes_away_when_the_time_is_taken_back() {
        let mut screen = Screen::new(2, names(&["One", "Two"]));
        screen.set_next_page_in(Some(Duration::from_secs(12)));

        screen.set_next_page_in(None);

        assert_eq!(screen.next_page_indicator_rect(), None);
    }

    #[test]
    fn a_part_of_a_second_counts_as_a_second() {
        let mut screen = Screen::new(2, names(&["One", "Two"]));
        let seconds_for = |time_left: Duration, screen: &mut Screen| {
            screen.set_next_page_in(Some(time_left));
            screen.seconds_to_next_page()
        };

        assert_eq!(seconds_for(Duration::from_secs(12), &mut screen), Some(12));
        assert_eq!(
            seconds_for(Duration::from_millis(11_200), &mut screen),
            Some(12)
        );
        assert_eq!(
            seconds_for(Duration::from_millis(300), &mut screen),
            Some(1)
        );
        assert_eq!(seconds_for(Duration::ZERO, &mut screen), Some(0));
    }

    #[test]
    fn tabs_that_fit_keep_their_width_next_to_the_indicator() {
        let mut screen = Screen::new(2, names(&["One", "Two", "Three"]));
        screen.set_size(1920.0, 1080.0);
        let without = screen.tab_rect(2);

        screen.set_next_page_in(Some(Duration::from_secs(5)));

        assert_eq!(screen.tab_rect(2), without);
    }

    #[test]
    fn tabs_that_do_not_fit_leave_room_for_the_indicator() {
        let mut screen = Screen::new(2, names(&["1", "2", "3", "4", "5", "6", "7"]));
        screen.set_size(800.0, 480.0);
        screen.set_next_page_in(Some(Duration::from_secs(5)));

        let last_tab = screen.tab_rect(6);
        let indicator = screen.next_page_indicator_rect();

        let (Some(last_tab), Some(indicator)) = (last_tab, indicator) else {
            panic!("the last tab and the indicator should both be there");
        };
        assert!(last_tab.right() <= indicator.left() + 0.01);
    }

    #[test]
    fn a_tap_on_the_indicator_is_not_a_tap_on_a_tab() {
        let mut screen = Screen::new(2, names(&["1", "2", "3", "4", "5", "6", "7"]));
        screen.set_size(800.0, 480.0);
        screen.set_next_page_in(Some(Duration::from_secs(5)));

        let Some(indicator) = screen.next_page_indicator_rect() else {
            panic!("there should be an indicator");
        };
        let inside = indicator.left() + indicator.width() / 2.0;

        assert_eq!(screen.tab_at(inside, 10.0), None);
    }

    #[test]
    fn a_size_that_is_not_real_is_ignored() {
        let mut screen = Screen::new(2, None);
        screen.set_size(800.0, 480.0);

        screen.set_size(0.0, 480.0);
        screen.set_size(800.0, 0.0);
        screen.set_size(-5.0, 480.0);
        screen.set_size(f32::NAN, 480.0);
        screen.set_size(800.0, f32::INFINITY);

        assert_close(screen.scale(), 480.0 / 696.0);
        assert_eq!(screen.grid(), (2, 2));
    }

    #[test]
    fn a_screen_whose_size_is_not_known_yet_is_not_made_smaller() {
        let screen = Screen::new(2, None);

        assert_eq!(screen.scale(), 1.0);
        assert_eq!(screen.to_layout(10.0, 20.0), (10.0, 20.0));
    }

    #[test]
    fn the_next_page_follows_and_the_first_follows_the_last() {
        let mut screen = Screen::new(2, names(&["One", "Two", "Three"]));
        let mut shown = vec![screen.active_page()];

        for _ in 0..4 {
            screen.show_next_page();
            shown.push(screen.active_page());
        }

        assert_eq!(shown, vec![0, 1, 2, 0, 1]);
    }

    #[test]
    fn a_screen_with_no_pages_has_no_next_page() {
        let mut screen = Screen::new(2, None);

        screen.show_next_page();

        assert_eq!(screen.active_page(), 0);
    }

    #[test]
    fn a_tile_is_shown_when_its_page_is() {
        let mut screen = Screen::new(2, names(&["One", "Two"]));
        let on_first_page = Tile::new(Widget::Value);
        let on_second_page = Tile::new(Widget::Value).with_page(1);

        assert!(screen.shows(&on_first_page));
        assert!(!screen.shows(&on_second_page));

        screen.show_page(1);

        assert!(!screen.shows(&on_first_page));
        assert!(screen.shows(&on_second_page));
    }

    #[test]
    fn nothing_is_animating_when_no_tile_waits() {
        let screen = Screen::new(2, None);
        let tiles = [Tile::new(Widget::Toggle), Tile::new(Widget::Value)];

        assert!(!screen.has_animation(&tiles));
    }

    #[test]
    fn a_waiting_toggle_that_is_shown_animates() {
        let screen = Screen::new(2, None);
        let mut toggle = Tile::new(Widget::Toggle);
        toggle.record(Ok(a_reading()));
        toggle.start_toggle();

        assert!(screen.has_animation(&[toggle]));
    }

    #[test]
    fn a_waiting_toggle_on_another_page_does_not_animate_the_screen() {
        let mut screen = Screen::new(2, names(&["One", "Two"]));
        let mut toggle = Tile::new(Widget::Toggle).with_page(1);
        toggle.record(Ok(a_reading()));
        toggle.start_toggle();
        let tiles = [toggle];

        assert!(!screen.has_animation(&tiles));

        screen.show_page(1);

        assert!(screen.has_animation(&tiles));
    }

    // -----------------------------------------------------------------
    // the grid
    // -----------------------------------------------------------------

    #[test]
    fn a_7_inch_screen_shows_two_columns_and_two_rows() {
        let screen = screen_of(None, None, 800.0, 480.0);

        assert_eq!(screen.grid(), (2, 2));
        assert_close(screen.scale(), 0.625);
    }

    #[test]
    fn a_1024_by_768_screen_shows_two_columns_and_two_rows_as_they_are() {
        let screen = screen_of(None, None, 1024.0, 768.0);

        assert_eq!(screen.grid(), (2, 2));
        assert_eq!(screen.scale(), 1.0);
    }

    #[test]
    fn a_full_hd_screen_shows_four_columns_and_three_rows() {
        let screen = screen_of(None, None, 1920.0, 1080.0);

        assert_eq!(screen.grid(), (4, 3));
        // three rows need 1100 in height, the screen has 1080
        assert_close(screen.scale(), 1080.0 / 1100.0);
    }

    #[test]
    fn a_1366_by_768_screen_shows_three_columns_and_two_rows() {
        let screen = screen_of(None, None, 1366.0, 768.0);

        assert_eq!(screen.grid(), (3, 2));
    }

    #[test]
    fn a_1024_by_600_screen_keeps_two_columns_and_two_rows_a_bit_smaller() {
        let screen = screen_of(None, None, 1024.0, 600.0);

        assert_eq!(screen.grid(), (2, 2));
        assert_close(screen.scale(), 600.0 / 768.0);
    }

    #[test]
    fn a_grid_is_not_picked_when_it_would_make_the_tiles_smaller_than_the_reference_grid() {
        // 2 by 2 is made smaller by 0.625 here, 3 by 2 would be 0.55
        let screen = screen_of(None, None, 800.0, 480.0);

        assert_eq!(screen.grid(), (2, 2));
    }

    #[test]
    fn a_tiny_screen_still_gets_the_reference_grid() {
        let screen = screen_of(None, None, 320.0, 240.0);

        assert_eq!(screen.grid(), (2, 2));
        assert!(screen.scale() > 0.0);
    }

    #[test]
    fn the_columns_of_the_layout_are_kept_and_the_rows_picked() {
        let on_the_7_inch = screen_of(Some(2), None, 800.0, 480.0);
        let on_full_hd = screen_of(Some(2), None, 1920.0, 1080.0);

        assert_eq!(on_the_7_inch.grid(), (2, 2));
        assert_eq!(on_full_hd.grid(), (2, 3));
    }

    #[test]
    fn the_rows_of_the_layout_are_kept_and_the_columns_picked() {
        let on_full_hd = screen_of(None, Some(2), 1920.0, 1080.0);
        let on_the_7_inch = screen_of(None, Some(2), 800.0, 480.0);

        assert_eq!(on_full_hd.grid(), (4, 2));
        assert_eq!(on_the_7_inch.grid(), (2, 2));
    }

    #[test]
    fn a_grid_given_in_full_is_used_and_made_smaller_to_fit() {
        let screen = screen_of(Some(4), Some(3), 800.0, 480.0);

        assert_eq!(screen.grid(), (4, 3));
        // 4 by 3 needs 1920 by 1100, the width is what does not fit
        assert_close(screen.scale(), 800.0 / 1920.0);
    }

    #[test]
    fn a_grid_given_in_full_is_not_made_bigger_than_it_is() {
        let screen = screen_of(Some(1), Some(1), 1920.0, 1080.0);

        assert_eq!(screen.grid(), (1, 1));
        assert_eq!(screen.scale(), 1.0);
    }

    #[test]
    fn zero_columns_or_rows_count_as_one() {
        let screen = screen_of(Some(0), Some(0), 1920.0, 1080.0);

        assert_eq!(screen.grid(), (1, 1));
    }

    #[test]
    fn the_nav_bar_takes_room_from_the_tiles() {
        let mut with_nav_bar = Screen::with_grid(None, None, names(&["One"]));
        with_nav_bar.set_size(1920.0, 1080.0);
        let mut without_nav_bar = Screen::with_grid(None, None, None);
        without_nav_bar.set_size(1920.0, 1080.0);

        assert_eq!(with_nav_bar.grid(), (4, 3));
        // without it the same grid fits at full size
        assert_eq!(without_nav_bar.grid(), (4, 3));
        assert_eq!(without_nav_bar.scale(), 1.0);
        assert!(with_nav_bar.scale() < 1.0);
    }

    #[test]
    fn the_grid_follows_the_size_when_it_changes() {
        let mut screen = Screen::with_grid(None, None, names(&["One", "Two"]));

        screen.set_size(800.0, 480.0);
        assert_eq!(screen.grid(), (2, 2));

        screen.set_size(1920.0, 1080.0);
        assert_eq!(screen.grid(), (4, 3));
    }

    #[test]
    fn tiles_fill_the_rows_of_the_grid_that_was_picked() {
        let screen = screen_of(None, None, 1920.0, 1080.0);

        // four columns, so the fifth tile is the first of the second row
        let fifth = view_of(&screen, 4);
        let first = view_of(&screen, 0);

        assert_eq!(fifth.left(), first.left());
        assert_eq!(fifth.top(), first.top() + TILE_HEIGHT + TILE_GAP);
    }

    #[test]
    fn a_tile_past_the_last_row_is_not_shown() {
        let screen = screen_of(None, None, 800.0, 480.0);

        // 2 by 2 holds four tiles
        assert!(screen.view_spanning(3, 1, 1).is_some());
        assert!(screen.view_spanning(4, 1, 1).is_none());
    }

    #[test]
    fn a_position_past_the_last_tab_finds_nothing() {
        let screen = Screen::new(2, names(&["One", "Two"]));

        assert_eq!(screen.tab_at(TAB_WIDTH * 2.0, 10.0), None);
        assert_eq!(screen.tab_at(900.0, 10.0), None);
    }

    #[test]
    fn a_position_below_the_bar_or_off_the_screen_finds_nothing() {
        let screen = Screen::new(2, names(&["One", "Two"]));

        assert_eq!(screen.tab_at(10.0, NAV_BAR_HEIGHT), None);
        assert_eq!(screen.tab_at(10.0, 200.0), None);
        assert_eq!(screen.tab_at(-5.0, 10.0), None);
        assert_eq!(screen.tab_at(10.0, -5.0), None);
    }

    #[test]
    fn there_are_no_tabs_without_pages() {
        let screen = Screen::new(2, None);

        assert_eq!(screen.tab_at(10.0, 10.0), None);
    }

    #[test]
    fn the_first_page_is_shown_at_the_start() {
        assert_eq!(Screen::new(2, names(&["One", "Two"])).active_page(), 0);
    }

    #[test]
    fn another_page_can_be_shown() {
        let mut screen = Screen::new(2, names(&["One", "Two"]));

        screen.show_page(1);

        assert_eq!(screen.active_page(), 1);
    }

    #[test]
    fn a_page_that_does_not_exist_is_ignored() {
        let mut screen = Screen::new(2, names(&["One", "Two"]));

        screen.show_page(2);

        assert_eq!(screen.active_page(), 0);
    }

    #[test]
    fn only_page_zero_exists_without_pages() {
        let mut screen = Screen::new(2, None);

        screen.show_page(1);

        assert_eq!(screen.active_page(), 0);
    }

    #[test]
    fn only_the_tiles_of_the_page_are_visible_with_their_position_on_it() {
        let tiles = [
            Tile::new(Widget::Value).with_page(0),
            Tile::new(Widget::Value).with_page(1),
            Tile::new(Widget::Value).with_page(1),
            Tile::new(Widget::Value).with_page(2),
        ];

        let on_page_one: Vec<(usize, usize)> = visible_tiles(&tiles, 1)
            .map(|(index, position, _)| (index, position))
            .collect();

        assert_eq!(on_page_one, vec![(1, 0), (2, 1)]);
    }

    #[test]
    fn a_page_with_no_tiles_shows_none() {
        let tiles = [Tile::new(Widget::Value)];

        assert_eq!(visible_tiles(&tiles, 3).count(), 0);
    }

    // wide tiles

    fn positions_of(tiles: &[Tile], page: usize, columns: usize) -> Vec<usize> {
        placed_tiles(tiles, page, columns, 100)
            .map(|(_, position, _)| position)
            .collect()
    }

    fn values(count: usize) -> Vec<Tile> {
        (0..count).map(|_| Tile::new(Widget::Value)).collect()
    }

    #[test]
    fn without_a_wide_tile_the_positions_follow_each_other() {
        let tiles = values(5);

        assert_eq!(positions_of(&tiles, 0, 3), vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn a_wide_tile_at_the_start_takes_the_first_row() {
        let mut tiles = vec![Tile::new(Widget::Log)];
        tiles.extend(values(2));

        assert_eq!(positions_of(&tiles, 0, 3), vec![0, 3, 4]);
    }

    #[test]
    fn a_wide_tile_after_a_part_of_a_row_starts_the_next_row() {
        let mut tiles = values(1);
        tiles.push(Tile::new(Widget::Log));
        tiles.extend(values(2));

        // the first row keeps its two free cells
        assert_eq!(positions_of(&tiles, 0, 3), vec![0, 3, 6, 7]);
    }

    #[test]
    fn a_wide_tile_after_a_full_row_does_not_leave_an_empty_row() {
        let mut tiles = values(3);
        tiles.push(Tile::new(Widget::Log));

        assert_eq!(positions_of(&tiles, 0, 3), vec![0, 1, 2, 3]);
    }

    #[test]
    fn two_wide_tiles_have_a_row_each() {
        let tiles = [Tile::new(Widget::Log), Tile::new(Widget::Log)];

        assert_eq!(positions_of(&tiles, 0, 3), vec![0, 3]);
    }

    #[test]
    fn tiles_that_fit_the_grid_are_not_past_it() {
        let tiles = values(6);

        assert!(tiles_past_the_grid(&tiles, 0, 3, 2).is_empty());
    }

    #[test]
    fn the_tiles_after_the_last_cell_are_past_the_grid() {
        let tiles = values(8);

        assert_eq!(tiles_past_the_grid(&tiles, 0, 3, 2), vec![6, 7]);
    }

    #[test]
    fn a_wide_tile_pushes_the_tiles_after_it_past_the_grid() {
        let mut tiles = values(4);
        tiles.push(Tile::new(Widget::Log));
        tiles.extend(values(1));

        // the wide tile starts a third row, so it and the tile after it are not shown
        assert_eq!(tiles_past_the_grid(&tiles, 0, 3, 2), vec![4, 5]);
    }

    #[test]
    fn a_wide_tile_in_the_last_row_is_not_past_the_grid() {
        let mut tiles = values(3);
        tiles.push(Tile::new(Widget::Log));

        assert!(tiles_past_the_grid(&tiles, 0, 3, 2).is_empty());
    }

    #[test]
    fn only_the_tiles_of_the_page_are_looked_at() {
        let tiles = [
            Tile::new(Widget::Value).with_page(0),
            Tile::new(Widget::Value).with_page(0),
            Tile::new(Widget::Value).with_page(1),
        ];

        assert_eq!(tiles_past_the_grid(&tiles, 0, 1, 1), vec![1]);
        assert!(tiles_past_the_grid(&tiles, 1, 1, 1).is_empty());
    }

    #[test]
    fn with_one_column_a_wide_tile_takes_one_cell() {
        let mut tiles = values(1);
        tiles.push(Tile::new(Widget::Log));
        tiles.extend(values(1));

        assert_eq!(positions_of(&tiles, 0, 1), vec![0, 1, 2]);
    }

    #[test]
    fn a_wide_tile_on_another_page_takes_no_room_on_this_one() {
        let tiles = [
            Tile::new(Widget::Value).with_page(0),
            Tile::new(Widget::Log).with_page(1),
            Tile::new(Widget::Value).with_page(0),
        ];

        assert_eq!(positions_of(&tiles, 0, 3), vec![0, 1]);
    }

    #[test]
    fn a_wide_tile_covers_all_the_columns_and_the_gaps_between_them() {
        let screen = Screen::new(3, None);
        let wide = Tile::new(Widget::Log);

        let narrow_first = view_of(&screen, 0);
        let narrow_last = view_of(&screen, 2);
        let wide_view = match screen.tile_view_for(0, &wide) {
            Some(view) => view.background,
            None => panic!("no view for the wide tile"),
        };

        assert_close(wide_view.left(), narrow_first.left());
        assert_close(wide_view.right(), narrow_last.right());
        assert_close(wide_view.top(), narrow_first.top());
        assert_close(wide_view.height(), narrow_first.height());
    }

    #[test]
    fn a_narrow_tile_has_the_same_view_with_or_without_the_tile() {
        let screen = Screen::new(3, None);
        let tile = Tile::new(Widget::Value);

        let from_tile = screen.tile_view_for(4, &tile).map(|view| view.background);
        let from_position = screen.view_spanning(4, 1, 1).map(|view| view.background);

        assert_eq!(from_tile, from_position);
    }

    #[test]
    fn a_wide_tile_in_a_one_column_grid_is_as_wide_as_any_tile() {
        let screen = Screen::new(1, None);
        let wide = Tile::new(Widget::Log);

        let wide_view = screen.tile_view_for(0, &wide).map(|view| view.background);
        let narrow_view = screen.view_spanning(0, 1, 1).map(|view| view.background);

        assert_eq!(wide_view, narrow_view);
    }

    #[test]
    fn a_wide_tile_past_the_last_row_is_not_shown() {
        let screen = screen_of(Some(2), Some(1), 1024.0, 768.0);
        let wide = Tile::new(Widget::Log);

        assert!(screen.tile_view_for(0, &wide).is_some());
        assert!(screen.tile_view_for(2, &wide).is_none());
    }

    #[test]
    fn a_log_tile_is_shown_when_it_is_on_the_page_that_is_shown() {
        let screen = Screen::new(2, names(&["One", "Two"]));
        let tiles = [
            Tile::new(Widget::Value).with_page(0),
            Tile::new(Widget::Log).with_page(1),
        ];

        assert!(!screen.shows_log(&tiles));
    }

    #[test]
    fn a_log_tile_on_the_page_that_is_shown_is_shown() {
        let screen = Screen::new(2, names(&["One", "Two"]));
        let tiles = [Tile::new(Widget::Log).with_page(0)];

        assert!(screen.shows_log(&tiles));
        assert!(!screen.shows_log(&[]));
    }

    #[test]
    fn only_a_log_tile_spans_the_row() {
        assert!(Tile::new(Widget::Log).spans_row());
        assert!(Tile::new(Widget::Text).spans_row());
        assert!(!Tile::new(Widget::Value).spans_row());
        assert!(!Tile::new(Widget::System).spans_row());
    }

    // an events tile takes the rest of the page

    fn events_view_at(screen: &Screen, position: usize) -> Rect {
        match screen.tile_view_for(position, &Tile::new(Widget::Events)) {
            Some(view) => view.background,
            None => panic!("no view for the events tile at {position}"),
        }
    }

    #[test]
    fn an_events_tile_on_the_first_row_takes_every_row_of_the_grid() {
        // 2 columns and 3 rows, the cells 0 and 1 are the first row and 4 and 5 the last
        let screen = screen_of(Some(2), Some(3), 800.0, 480.0);

        let events = events_view_at(&screen, 0);

        assert_close(events.top(), view_of(&screen, 0).top());
        assert_close(events.bottom(), view_of(&screen, 4).bottom());
        assert_close(events.left(), view_of(&screen, 0).left());
        assert_close(events.right(), view_of(&screen, 1).right());
    }

    #[test]
    fn an_events_tile_on_a_later_row_goes_from_there_to_the_last_row() {
        let screen = screen_of(Some(2), Some(3), 800.0, 480.0);

        let events = events_view_at(&screen, 2);

        assert_close(events.top(), view_of(&screen, 2).top());
        assert_close(events.bottom(), view_of(&screen, 4).bottom());
    }

    #[test]
    fn an_events_tile_on_the_last_row_is_one_row_tall() {
        let screen = screen_of(Some(2), Some(3), 800.0, 480.0);

        let events = events_view_at(&screen, 4);

        assert_close(events.height(), view_of(&screen, 4).height());
    }

    #[test]
    fn an_events_tile_covers_the_gaps_between_the_rows_it_takes() {
        let screen = screen_of(Some(2), Some(3), 800.0, 480.0);

        let events = events_view_at(&screen, 0);

        assert_close(
            events.height(),
            3.0 * view_of(&screen, 0).height() + 2.0 * TILE_GAP,
        );
    }

    #[test]
    fn tiles_after_an_events_tile_have_no_place() {
        let tiles = [Tile::new(Widget::Events), Tile::new(Widget::Value)];

        assert_eq!(tiles_past_the_grid(&tiles, 0, 2, 3), vec![1]);
    }

    #[test]
    fn tiles_before_an_events_tile_keep_their_places() {
        let tiles = [
            Tile::new(Widget::Value),
            Tile::new(Widget::Value),
            Tile::new(Widget::Events),
            Tile::new(Widget::Value),
        ];

        assert_eq!(positions_of(&tiles, 0, 2)[..3], [0, 1, 2]);
        assert_eq!(tiles_past_the_grid(&tiles, 0, 2, 3), vec![3]);
    }

    #[test]
    fn an_events_tile_alone_on_its_page_is_not_past_the_grid() {
        let tiles = [Tile::new(Widget::Events)];

        assert!(tiles_past_the_grid(&tiles, 0, 2, 3).is_empty());
    }

    #[test]
    fn an_events_tile_on_another_page_takes_no_room_on_this_one() {
        let tiles = [
            Tile::new(Widget::Events).with_page(1),
            Tile::new(Widget::Value).with_page(0),
        ];

        assert!(tiles_past_the_grid(&tiles, 0, 2, 3).is_empty());
    }

    #[test]
    fn only_an_events_tile_fills_the_rest_of_the_page() {
        assert!(Tile::new(Widget::Events).fills_rest_of_page());
        assert!(!Tile::new(Widget::Log).fills_rest_of_page());
        assert!(!Tile::new(Widget::Text).fills_rest_of_page());
        assert!(!Tile::new(Widget::Value).fills_rest_of_page());
    }

    #[test]
    fn an_events_tile_spans_the_row() {
        assert!(Tile::new(Widget::Events).spans_row());
    }
}
