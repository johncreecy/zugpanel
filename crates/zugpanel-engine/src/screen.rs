use tiny_skia::Rect;

use crate::{Tile, View};

// layout of the tiles on the screen
const SCREEN_MARGIN: f32 = 32.0;
const TILE_GAP: f32 = 32.0;
const TILE_WIDTH: f32 = 440.0;
const TILE_HEIGHT: f32 = 300.0;

// the nav bar across the top, every tab has the same width
pub(crate) const NAV_BAR_HEIGHT: f32 = 72.0;
// the width of a tab, tabs share the width of the screen when there are too many to fit at this width
pub(crate) const TAB_WIDTH: f32 = 220.0;
// the width of the screen until it is known, a tap can come before the first frame
const DEFAULT_SCREEN_WIDTH: f32 = 1024.0;

/// What is on the screen: the tiles in rows, and a nav bar across the top when there are pages
///
/// The tiles keep their size whatever the size of the screen is, only the tabs are spread over its width
pub struct Screen {
    columns: usize,
    width: f32,
    page_names: Option<Vec<String>>,
    active_page: usize,
    pressed_tab: Option<usize>,
}

impl Screen {
    /// `columns` is how many tiles go side by side before a new row starts
    /// `page_names` are the tabs of the nav bar, `None` for no pages and no nav bar
    pub fn new(columns: usize, page_names: Option<Vec<String>>) -> Self {
        Self {
            columns: columns.max(1),
            width: DEFAULT_SCREEN_WIDTH,
            page_names,
            active_page: 0,
            pressed_tab: None,
        }
    }

    /// Tells the screen how wide it is, tabs that would not fit are made narrower
    /// Does nothing for a width that is not a real width
    pub fn set_width(&mut self, width: f32) {
        if width.is_finite() && width > 0.0 {
            self.width = width;
        }
    }

    /// How wide each tab is, the usual width unless that would take more than the screen
    pub(crate) fn tab_width(&self) -> f32 {
        let tab_count = self.page_names.as_ref().map_or(0, Vec::len);
        if tab_count == 0 {
            return TAB_WIDTH;
        }

        TAB_WIDTH.min(self.width / tab_count as f32)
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

    /// Where a tile is, counting from the first tile of the page that is shown
    /// Tiles fill a row from the left, then continue on the next row
    pub(crate) fn tile_view(&self, position: usize) -> Option<View> {
        let column = position % self.columns;
        let row = position / self.columns;

        let left = SCREEN_MARGIN + column as f32 * (TILE_WIDTH + TILE_GAP);
        let top = self.top_of_tiles() + row as f32 * (TILE_HEIGHT + TILE_GAP);

        Some(View {
            background: Rect::from_xywh(left, top, TILE_WIDTH, TILE_HEIGHT)?,
        })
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

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Widget;

    fn names(names: &[&str]) -> Option<Vec<String>> {
        Some(names.iter().map(|name| name.to_string()).collect())
    }

    fn view_of(screen: &Screen, position: usize) -> Rect {
        match screen.tile_view(position) {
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
        assert_eq!(second.left(), first.left() + TILE_WIDTH + TILE_GAP);
        assert_eq!(third.left(), first.left());
        assert_eq!(third.top(), first.top() + TILE_HEIGHT + TILE_GAP);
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
        screen.set_width(1024.0);

        assert_eq!(
            screen.tab_rect(3).map(|rect| rect.right()),
            Some(4.0 * TAB_WIDTH)
        );
    }

    #[test]
    fn tabs_that_would_not_fit_share_the_width_of_the_screen() {
        let mut screen = Screen::new(2, names(&["1", "2", "3", "4", "5", "6"]));
        screen.set_width(1020.0);

        let last = screen.tab_rect(5);

        assert_eq!(last.map(|rect| rect.width()), Some(170.0));
        assert_eq!(last.map(|rect| rect.right()), Some(1020.0));
    }

    #[test]
    fn a_tap_finds_the_narrower_tabs() {
        let mut screen = Screen::new(2, names(&["1", "2", "3", "4", "5", "6"]));
        screen.set_width(1020.0);

        assert_eq!(screen.tab_at(10.0, 10.0), Some(0));
        assert_eq!(screen.tab_at(175.0, 10.0), Some(1));
        assert_eq!(screen.tab_at(1010.0, 10.0), Some(5));
        // the screen ends here, so does the last tab
        assert_eq!(screen.tab_at(1030.0, 10.0), None);
    }

    #[test]
    fn a_narrower_screen_makes_the_tabs_narrower_still() {
        let mut screen = Screen::new(2, names(&["1", "2", "3"]));
        screen.set_width(300.0);

        assert_eq!(screen.tab_rect(0).map(|rect| rect.width()), Some(100.0));
    }

    #[test]
    fn a_width_that_is_not_real_is_ignored() {
        let mut screen = Screen::new(2, names(&["1", "2", "3", "4", "5", "6"]));
        screen.set_width(1020.0);

        screen.set_width(0.0);
        screen.set_width(-5.0);
        screen.set_width(f32::NAN);
        screen.set_width(f32::INFINITY);

        assert_eq!(screen.tab_rect(0).map(|rect| rect.width()), Some(170.0));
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
}
