//! Draws a part of a folding ruler.

use gpui_kit::{
    App, Bounds, Hsla, IntoElement, PathBuilder, Pixels, Point, Styled as _, Window, canvas,
    component::ActiveTheme as _, point, px, rems,
};
use kogu_ui::theme::ruler_color;

/// The width of a part. The lengths of the module are in rems.
const WIDTH: f32 = 1.75;
/// The distance of the hinges from the middle of the strip. The hinges alternate between
/// both sides, so the ruler looks half open.
const RISE: f32 = 0.2;
/// The length of a part beyond its hinges.
const OVERHANG: f32 = 0.5;
const CORNER: f32 = 0.5;
/// The distance between two ticks.
const TICK_DISTANCE: f32 = 0.375;
/// The lengths of a tick for a millimeter and for five millimeters.
const TICKS: (f32, f32) = (0.22, 0.36);
/// Every tick with the number has the larger length.
const LONG_TICK: usize = 5;
/// The width of the focus ring, in pixels.
const RING: f32 = 2.;
/// The radii of a hinge and of the pin in it.
const HINGE: (f32, f32) = (0.3125, 0.125);
/// The angle of a new part at the start of its movement, in degrees.
const FOLDED: f32 = 24.;
/// The parts of the yellow in a step that is not the present one.
const TINTS: (f32, f32) = (0.32, 0.55);

/// The direction from the first hinge of a part to its second hinge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tilt {
    Up,
    Down,
}

/// A part of the ruler between two hinges.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub tilt: Tilt,
    /// Whether the part has a hinge at its start. The first part has none.
    pub has_hinge: bool,
    /// Whether no part covers the end of the part.
    pub is_last: bool,
    pub is_present: bool,
    pub is_hovered: bool,
    /// Whether the part shows the focus of the keyboard.
    pub has_ring: bool,
}

struct Colors {
    surface: Hsla,
    outline: Hsla,
    ticks: Hsla,
    hinge: Hsla,
    pin: Hsla,
    ring: Hsla,
}

impl Part {
    /// Returns the drawing, which fills its parent. `open` goes from 0 to 1 while a new
    /// part opens.
    pub fn element(self, open: f32) -> impl IntoElement {
        canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| self.paint(bounds, open, window, cx),
        )
        .absolute()
        .inset_0()
    }

    fn colors(self, cx: &App) -> Colors {
        let theme = cx.theme();
        let ruler = ruler_color(cx);
        let tint = if self.is_hovered { TINTS.1 } else { TINTS.0 };
        let (surface, text) = if self.is_present {
            (ruler, theme.primary_foreground)
        } else {
            (
                theme.background.blend(ruler.opacity(tint)),
                theme.foreground,
            )
        };
        Colors {
            surface,
            outline: surface.blend(text.opacity(0.45)),
            ticks: surface.blend(text.opacity(0.6)),
            hinge: theme.background,
            pin: theme.foreground,
            ring: text,
        }
    }

    fn paint(self, bounds: Bounds<Pixels>, open: f32, window: &mut Window, cx: &App) {
        let size = window.rem_size();
        let unit = |length: f32| f32::from(rems(length).to_pixels(size));
        let colors = self.colors(cx);
        let rise = match self.tilt {
            Tilt::Up => unit(RISE),
            Tilt::Down => -unit(RISE),
        };
        let start = bounds.origin + point(px(0.), bounds.size.height / 2. + px(rise));
        let across = f32::from(bounds.size.width);
        let along = across.hypot(2. * rise);
        let angle = (-2. * rise).atan2(across).to_degrees() - FOLDED * (1. - open);
        let length = along * open;
        // Every shape is horizontal, and starts at the hinge.
        let mut draw = |mut path: PathBuilder, color| {
            path.rotate(angle);
            path.translate(start);
            // A part without an area has no path.
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        };

        let (half, overhang, corner) = (unit(WIDTH) / 2., unit(OVERHANG), unit(CORNER));
        let end = length + overhang;
        let shape = |path, end: f32, inset: f32| {
            let first = at(-overhang + inset, -half + inset);
            let last = at(end - inset, half - inset);
            rounded(path, first, last, corner - inset)
        };
        draw(shape(PathBuilder::fill(), end, 0.), colors.surface);
        // The line stays inside the surface.
        draw(shape(PathBuilder::stroke(px(1.)), end, 0.5), colors.outline);

        let distance = unit(TICK_DISTANCE);
        let mut ticks = PathBuilder::stroke(px(1.));
        let mut number = 1;
        while (number as f32) * distance < length {
            let place = number as f32 * distance;
            let tick = if number % LONG_TICK == 0 {
                TICKS.1
            } else {
                TICKS.0
            };
            ticks.move_to(at(place, -half + 1.));
            ticks.line_to(at(place, -half + unit(tick)));
            number += 1;
        }
        draw(ticks, colors.ticks);

        if self.has_ring {
            // The next part covers the end, so the ring stops before it.
            let end = if self.is_last { end } else { length - overhang };
            let ring = shape(PathBuilder::stroke(px(RING)), end, RING / 2.);
            draw(ring, colors.ring);
        }
        if self.has_hinge {
            draw(circle(PathBuilder::fill(), unit(HINGE.0)), colors.hinge);
            draw(
                circle(PathBuilder::stroke(px(1.)), unit(HINGE.0)),
                colors.outline,
            );
            draw(circle(PathBuilder::fill(), unit(HINGE.1)), colors.pin);
        }
    }
}

fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

/// Adds a rectangle with round corners.
fn rounded(
    mut path: PathBuilder,
    first: Point<Pixels>,
    last: Point<Pixels>,
    corner: f32,
) -> PathBuilder {
    let corner = px(corner);
    let (left, top, right, bottom) = (first.x, first.y, last.x, last.y);
    path.move_to(point(left + corner, top));
    path.line_to(point(right - corner, top));
    path.curve_to(point(right, top + corner), point(right, top));
    path.line_to(point(right, bottom - corner));
    path.curve_to(point(right - corner, bottom), point(right, bottom));
    path.line_to(point(left + corner, bottom));
    path.curve_to(point(left, bottom - corner), point(left, bottom));
    path.line_to(point(left, top + corner));
    path.curve_to(point(left + corner, top), point(left, top));
    path.close();
    path
}

/// Adds a circle around the hinge.
fn circle(mut path: PathBuilder, radius: f32) -> PathBuilder {
    let radii = at(radius, radius);
    path.move_to(at(-radius, 0.));
    path.arc_to(radii, px(0.), false, true, at(radius, 0.));
    path.arc_to(radii, px(0.), false, true, at(-radius, 0.));
    path.close();
    path
}
