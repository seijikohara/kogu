//! The horizontal position that both sides share.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{Bounds, Pixels, Point, Size, component::scroll::ScrollbarHandle, point, px, size};

#[derive(Clone, Default)]
pub struct Sideways(Rc<RefCell<State>>);

#[derive(Default)]
struct State {
    offset: Pixels,
    /// The greatest offset.
    limit: Pixels,
    viewport: Bounds<Pixels>,
}

impl Sideways {
    pub fn offset(&self) -> Pixels {
        self.0.borrow().offset
    }

    /// Moves the text, and returns whether the position changed.
    pub fn move_by(&self, distance: Pixels) -> bool {
        let mut state = self.0.borrow_mut();
        let old = state.offset;
        state.offset = (old + distance).clamp(px(0.), state.limit);
        state.offset != old
    }

    /// Sets the space from the last layout.
    pub fn set_space(&self, viewport: Bounds<Pixels>, limit: Pixels) {
        let mut state = self.0.borrow_mut();
        state.viewport = viewport;
        state.limit = limit.max(px(0.));
        state.offset = state.offset.min(state.limit);
    }
}

impl ScrollbarHandle for Sideways {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.0.borrow().viewport
    }

    fn offset(&self) -> Point<Pixels> {
        point(-self.0.borrow().offset, px(0.))
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        let mut state = self.0.borrow_mut();
        state.offset = (-offset.x).clamp(px(0.), state.limit);
    }

    fn content_size(&self) -> Size<Pixels> {
        let state = self.0.borrow();
        let viewport = state.viewport.size;
        size(viewport.width + state.limit, viewport.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_position_stays_inside_the_text() {
        let sideways = Sideways::default();
        assert!(!sideways.move_by(px(10.)));
        sideways.set_space(Bounds::default(), px(50.));
        assert!(sideways.move_by(px(80.)));
        assert_eq!(sideways.offset(), px(50.));
        sideways.set_space(Bounds::default(), px(20.));
        assert_eq!(sideways.offset(), px(20.));
        sideways.set_offset(point(px(-5.), px(0.)));
        assert_eq!(ScrollbarHandle::offset(&sideways), point(px(-5.), px(0.)));
        assert!(sideways.move_by(px(-9.)));
        assert_eq!(sideways.offset(), px(0.));
    }
}
