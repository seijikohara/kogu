//! Invented results with formatted texts.

use gpui_kit::{
    App, Window, component::WindowExt as _, test::TestEventExt as _, test::TestWindowExt as _,
};
use kogu_tool::{Diff, DiffLine, DiffRow, Mark, Marks, Part, Report, Tone};

const ORDERS: &str = "\
2026-01-14  12 lanterns for Okayama, 38,400 JPY
2026-02-03  4 lanterns for Turku, 12,800 JPY
No order in March
2026-04-21  130 lanterns for the festival of the harbor, which needs all of them before the \
first of August, 416,000 JPY
";

/// The matches of `(?<year>\d{4})-(\d{2})-\d{2}`, as the tool for patterns shows them.
pub fn marks() -> Report {
    let starts = ORDERS.match_indices("2026-").map(|(start, _)| start);
    let marks = starts.enumerate().flat_map(|(number, start)| {
        let mark = |from: usize, to: usize, color, label: String| Mark {
            range: start + from..start + to,
            color,
            label,
        };
        [
            mark(0, 10, 0, format!("Match {}", number + 1)),
            mark(0, 4, 1, "Group 1: year".to_owned()),
            mark(5, 7, 2, "Group 2".to_owned()),
        ]
    });
    Report::new().note(Tone::Plain, "3 matches").with(Marks {
        title: "Text".to_owned(),
        content: ORDERS.to_owned(),
        marks: marks.collect(),
    })
}

/// Moves the pointer to the year in the first line.
pub fn point_at_mark(window: &mut Window, cx: &mut App) {
    window.click("marks", cx);
    let Some(editor) = window.focused_input(cx) else {
        return;
    };
    let editor = editor.as_editor().expect("the marks are in an editor");
    let place = editor.read(cx).range_to_bounds(&(1..2));
    if let Some(place) = place {
        window.pointer_move(place.center(), None, cx);
    }
}

/// Creates a comparison with 60 lines, a wide character, a tab, and a long line.
pub fn diff() -> Report {
    let line = |number: usize, text: &str, change: &str| {
        let start = text.find(change).unwrap_or_default();
        let range = start..start + change.len();
        Some(DiffLine {
            number,
            text: text.to_owned(),
            changes: if range.is_empty() {
                Vec::new()
            } else {
                vec![range]
            },
        })
    };
    let equal = |left, right, text: &str| DiffRow {
        left: line(left, text, ""),
        right: line(right, text, ""),
        is_equal: true,
    };
    let mut rows: Vec<_> = (1..=12)
        .map(|number| {
            equal(
                number,
                number,
                &format!("let lantern_{number} = shop.find({number});"),
            )
        })
        .collect();
    rows.push(DiffRow {
        left: line(13, "    let color = \"red\";", "red"),
        right: line(13, "    let color = \"warm white\";", "warm white"),
        is_equal: false,
    });
    rows.push(DiffRow {
        left: line(14, "    lantern.fold();", ""),
        right: None,
        is_equal: false,
    });
    rows.push(equal(15, 14, "\tlantern.open(); // 提灯を開く"));
    rows.push(DiffRow {
        left: None,
        right: line(15, "    lantern.light();", ""),
        is_equal: false,
    });
    rows.extend((16..=40).map(|number| equal(number, number, "    lantern.wait();")));
    let long = "    let text = \"The lantern of the harbor needs a new candle after each night with \
                rain, and the shop delivers it before noon\";";
    rows.push(DiffRow {
        left: line(41, long, "candle"),
        right: line(41, &long.replace("candle", "lamp"), "lamp"),
        is_equal: false,
    });
    rows.extend((42..=60).map(|number| equal(number, number, "    lantern.close();")));
    Report::new().with(Diff {
        left: "Original".to_owned(),
        right: "Changed".to_owned(),
        rows,
    })
}

pub fn show_changes(window: &mut Window, cx: &mut App) {
    window.click("only-changes", cx);
    window.render_frame(cx);
    window.click("next-change", cx);
}

pub fn markdown() -> Report {
    let text = "\
# Paper lanterns

A **lantern** needs [a dry place](https://example.com/care) and `4` hours to dry. The \
[old page](javascript:alert) is not available.

![A red lantern](https://example.com/red.png)

## Sizes

| Name | Height | Price |
| --- | ---: | ---: |
| Small | 12 cm | 1,200 JPY |
| Large | 48 cm | 6,800 JPY |

1. Unfold the paper.
2. Add the lamp.
   - The lamp has 2 W.
   - A candle is <b>not</b> permitted.

- [x] Order the paper
- [ ] Paint the frame

> The shop is closed in August.

```rust
fn main() {
    println!(\"lantern\");
}
```
";
    Report::new().with(Part::Markdown(text.to_owned()))
}
