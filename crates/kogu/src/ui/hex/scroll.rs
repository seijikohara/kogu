//! The visible rows of the grid.
//!
//! A file with 1 GB has 62,500,000 rows. A 32-bit number of pixels is too coarse for
//! them, so the first visible row is a 64-bit number, and the scrollbar gets a smaller
//! scale.

use std::{cell::RefCell, ops::Range, rc::Rc};

use gpui_kit::{Bounds, Pixels, Point, Size, base::ScrollbarHandle, point, px, size};

/// The highest content for the scrollbar. Each pixel of a 32-bit number is exact below
/// 16,000,000.
const LONGEST: f64 = 4_000_000.;

#[derive(Clone, Copy, Debug, Default)]
struct State {
    /// The first visible row. The fraction is the hidden part of the row.
    top: f64,
    /// The hidden width at the left edge.
    left: Pixels,
    rows: u64,
    row_height: Pixels,
    row_width: Pixels,
    bounds: Bounds<Pixels>,
}

impl State {
    /// Returns the height of the view, in rows.
    fn height(&self) -> f64 {
        if self.row_height > px(0.) {
            f64::from(self.bounds.size.height) / f64::from(self.row_height)
        } else {
            0.
        }
    }

    fn last_top(&self) -> f64 {
        (self.rows as f64 - self.height()).max(0.)
    }

    fn last_left(&self) -> Pixels {
        (self.row_width - self.bounds.size.width).max(px(0.))
    }

    fn move_to(&mut self, top: f64, left: Pixels) {
        self.top = top.clamp(0., self.last_top());
        self.left = left.clamp(px(0.), self.last_left());
    }

    /// Returns the height of the content for the scrollbar.
    fn content_height(&self) -> f64 {
        (self.rows as f64 * f64::from(self.row_height)).min(LONGEST)
    }

    /// Returns the longest way of the scrollbar.
    fn way(&self) -> f64 {
        (self.content_height() - f64::from(self.bounds.size.height)).max(0.)
    }
}

/// The position of the view in the rows. A copy has the same state.
#[derive(Clone, Debug, Default)]
pub struct GridScroll(Rc<RefCell<State>>);

impl GridScroll {
    /// Takes the sizes of the present frame.
    pub fn measure(&self, bounds: Bounds<Pixels>, rows: u64, row: Size<Pixels>) {
        let mut state = self.0.borrow_mut();
        state.bounds = bounds;
        state.rows = rows;
        state.row_height = row.height;
        state.row_width = row.width;
        let (top, left) = (state.top, state.left);
        state.move_to(top, left);
    }

    pub fn bounds(&self) -> Bounds<Pixels> {
        self.0.borrow().bounds
    }

    /// Returns the rows that are visible, at least in part.
    pub fn visible(&self) -> Range<u64> {
        let state = self.0.borrow();
        let end = (state.top + state.height()).ceil() as u64;
        state.top as u64..end.min(state.rows)
    }

    /// Returns the number of complete rows in the view.
    pub fn page(&self) -> u64 {
        (self.0.borrow().height() as u64).max(1)
    }

    /// Returns the upper left corner of a row in the view.
    pub fn origin(&self, row: u64) -> Point<Pixels> {
        let state = self.0.borrow();
        let top = (row as f64 - state.top) * f64::from(state.row_height);
        point(-state.left, px(top as f32))
    }

    /// Returns the row at a height in the window, and the distance from the left edge of
    /// the row.
    pub fn hit(&self, position: Point<Pixels>) -> (u64, Pixels) {
        let state = self.0.borrow();
        let inside = position - state.bounds.origin;
        let row = state.top + f64::from(inside.y) / f64::from(state.row_height).max(1.);
        let row = (row.max(0.) as u64).min(state.rows.saturating_sub(1));
        (row, inside.x + state.left)
    }

    /// Makes a row the first visible one.
    pub fn show_from(&self, row: u64) {
        let mut state = self.0.borrow_mut();
        let left = state.left;
        state.move_to(row as f64, left);
    }

    /// Moves the content by a distance.
    pub fn move_by(&self, distance: Point<Pixels>) {
        let mut state = self.0.borrow_mut();
        let rows = f64::from(distance.y) / f64::from(state.row_height).max(1.);
        let (top, left) = (state.top - rows, state.left - distance.x);
        state.move_to(top, left);
    }

    /// Makes a part of a row visible. A row far away gets to the middle of the view.
    pub fn reveal(&self, row: u64, part: Range<Pixels>) {
        let mut state = self.0.borrow_mut();
        let (row, height) = (row as f64, state.height());
        if height <= 0. {
            // The view had no drawing yet.
            return;
        }
        let below = row + 1. - (state.top + height);
        let top = if row >= state.top && below <= 0. {
            state.top
        } else if below > height || state.top - row > height {
            row - (height - 1.) / 2.
        } else if below > 0. {
            state.top + below
        } else {
            row
        };
        let width = state.bounds.size.width;
        let left = if part.start < state.left {
            part.start
        } else {
            state.left.max(part.end - width)
        };
        state.move_to(top, left);
    }
}

impl ScrollbarHandle for GridScroll {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.bounds()
    }

    fn offset(&self) -> Point<Pixels> {
        let state = self.0.borrow();
        let last = state.last_top();
        let share = if last > 0. { state.top / last } else { 0. };
        point(-state.left, px(-(share * state.way()) as f32))
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        let mut state = self.0.borrow_mut();
        let way = state.way();
        let share = if way > 0. {
            f64::from(-offset.y) / way
        } else {
            0.
        };
        let top = share * state.last_top();
        state.move_to(top, -offset.x);
    }

    fn content_size(&self) -> Size<Pixels> {
        let state = self.0.borrow();
        size(state.row_width, px(state.content_height() as f32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns a view with 10 rows of 20 pixels.
    fn view(rows: u64) -> GridScroll {
        let scroll = GridScroll::default();
        let bounds = Bounds::new(point(px(100.), px(50.)), size(px(300.), px(200.)));
        scroll.measure(bounds, rows, size(px(400.), px(20.)));
        scroll
    }

    #[test]
    fn a_row_gets_visible_with_the_shortest_way() {
        let scroll = view(1_000);
        let part = px(0.)..px(10.);
        assert_eq!(scroll.visible(), 0..10);
        scroll.reveal(10, part.clone());
        assert_eq!(scroll.visible(), 1..11);
        scroll.reveal(5, part.clone());
        assert_eq!(scroll.visible(), 1..11);
        scroll.reveal(0, part.clone());
        assert_eq!(scroll.visible(), 0..10);
        // A distant row gets to the middle.
        scroll.reveal(500, part.clone());
        assert!(scroll.visible().contains(&496) && scroll.visible().contains(&504));
        scroll.reveal(999, part);
        assert_eq!(scroll.visible(), 990..1_000);
        scroll.reveal(999, px(390.)..px(400.));
        assert_eq!(scroll.origin(999), point(px(-100.), px(180.)));
    }

    #[test]
    fn the_last_rows_of_a_large_file_have_an_exact_place() {
        const ROWS: u64 = 62_500_001;
        let scroll = view(ROWS);
        scroll.set_offset(point(px(0.), -scroll.content_size().height));
        assert_eq!(scroll.visible(), ROWS - 10..ROWS);
        assert_eq!(scroll.origin(ROWS - 1).y, px(180.));
        let position = point(px(130.), px(50. + 189.));
        assert_eq!(scroll.hit(position), (ROWS - 1, px(30.)));
        scroll.move_by(point(px(0.), px(20.)));
        assert_eq!(scroll.visible(), ROWS - 11..ROWS - 1);
        // The scrollbar returns to the same place.
        let offset = scroll.offset();
        scroll.set_offset(offset);
        assert!(scroll.visible().contains(&(ROWS - 5)));
    }

    #[test]
    fn the_view_stays_in_the_rows() {
        let scroll = view(5);
        scroll.move_by(point(px(50.), px(50.)));
        assert_eq!(scroll.origin(0), point(px(0.), px(0.)));
        scroll.move_by(point(px(-500.), px(-500.)));
        assert_eq!(scroll.origin(0), point(px(-100.), px(0.)));
        assert_eq!(scroll.hit(point(px(0.), px(900.))).0, 4);
        assert_eq!(view(0).visible(), 0..0);
    }
}
