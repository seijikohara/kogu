//! The colored areas of a text, and their explanations.

use std::{cmp::Reverse, collections::BTreeMap, ops::Range};

use kogu_tool::{Mark, Marks};

/// A part of the text with one color. Areas do not overlap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Area {
    pub range: Range<usize>,
    pub color: usize,
}

/// Returns the areas in the order of the text. A mark inside another mark has its own
/// color.
pub fn areas(marks: &Marks) -> Vec<Area> {
    let is_visible =
        |mark: &&Mark| !mark.range.is_empty() && marks.content.get(mark.range.clone()).is_some();
    let mut sorted: Vec<_> = marks.marks.iter().filter(is_visible).collect();
    sorted.sort_by_key(|mark| (mark.range.start, Reverse(mark.range.end)));
    let mut areas = Vec::new();
    // The marks around the position. The last one is the innermost.
    let mut open: Vec<&Mark> = Vec::new();
    let mut position = 0;
    for mark in sorted {
        close(&mut open, &mut position, mark.range.start, &mut areas);
        position = mark.range.start;
        open.push(mark);
    }
    close(&mut open, &mut position, usize::MAX, &mut areas);
    areas
}

/// Adds the areas of the open marks up to an end.
fn close(open: &mut Vec<&Mark>, position: &mut usize, end: usize, areas: &mut Vec<Area>) {
    while let Some(mark) = open.last() {
        let stop = mark.range.end.min(end);
        if *position < stop {
            areas.push(Area {
                range: *position..stop,
                color: mark.color,
            });
            *position = stop;
        }
        if mark.range.end > end {
            return;
        }
        open.pop();
    }
}

/// Returns the numbers of the marks around a character. The first one is the outermost.
pub fn marks_at(marks: &Marks, offset: usize) -> Vec<usize> {
    let is_around = |(_, mark): &(usize, &Mark)| mark.range.contains(&offset);
    let mut found: Vec<_> = marks.marks.iter().enumerate().filter(is_around).collect();
    found.sort_by_key(|(_, mark)| (mark.range.start, Reverse(mark.range.end)));
    found.into_iter().map(|(number, _)| number).collect()
}

/// Returns one explanation for each color, in the order of the colors.
///
/// Marks with one color can have different labels, such as `Match 1` and `Match 2`. The
/// explanation then contains only the words at the start that all labels have.
pub fn legend(marks: &[Mark]) -> Vec<(usize, String)> {
    let mut labels: BTreeMap<usize, &str> = BTreeMap::new();
    for mark in marks {
        labels
            .entry(mark.color)
            .and_modify(|label| *label = common_words(label, &mark.label))
            .or_insert(&mark.label);
    }
    let has_text = |(_, label): &(usize, &str)| !label.is_empty();
    let labels = labels.into_iter().filter(has_text);
    labels
        .map(|(color, label)| (color, label.to_owned()))
        .collect()
}

/// Returns the words at the start of both texts.
fn common_words<'a>(left: &'a str, right: &str) -> &'a str {
    if left == right {
        return left;
    }
    let mut end = 0;
    for (left, right) in left.split_inclusive(' ').zip(right.split_inclusive(' ')) {
        if left.trim_end() != right.trim_end() {
            break;
        }
        end += left.len();
    }
    left[..end].trim_end_matches([' ', ':', ','])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(range: Range<usize>, color: usize, label: &str) -> Mark {
        Mark {
            range,
            color,
            label: label.to_owned(),
        }
    }

    fn marks(content: &str, marks: Vec<Mark>) -> Marks {
        Marks {
            title: String::new(),
            content: content.to_owned(),
            marks,
        }
    }

    fn area(range: Range<usize>, color: usize) -> Area {
        Area { range, color }
    }

    #[test]
    fn a_mark_inside_another_mark_divides_it() {
        let text = marks(
            "2026-01-31 and more",
            vec![
                mark(0..10, 0, "Match 1"),
                mark(0..4, 1, "Group 1"),
                mark(5..10, 2, "Group 2"),
                mark(8..10, 3, "Group 3"),
                mark(15..19, 0, "Match 2"),
            ],
        );
        let expected = [
            area(0..4, 1),
            area(4..5, 0),
            area(5..8, 2),
            area(8..10, 3),
            area(15..19, 0),
        ];
        assert_eq!(areas(&text), expected);
        assert_eq!(marks_at(&text, 9), [0, 2, 3]);
        assert_eq!(marks_at(&text, 10), Vec::<usize>::new());
    }

    #[test]
    fn unusual_marks_create_valid_areas() {
        let crossed = vec![mark(0..4, 0, "a"), mark(2..6, 1, "b"), mark(3..3, 2, "c")];
        assert_eq!(
            areas(&marks("abcdefgh", crossed)),
            [area(0..2, 0), area(2..6, 1)]
        );
        // The first mark is longer than the text, and the second one divides a character.
        let wrong = vec![mark(0..9, 0, "a"), mark(1..3, 1, "b")];
        assert!(areas(&marks("あ", wrong)).is_empty());
    }

    #[test]
    fn a_legend_has_one_entry_for_each_color() {
        let marks = [
            mark(0..9, 0, "Match 1"),
            mark(0..4, 1, "Group 1: year"),
            mark(10..19, 0, "Match 2"),
            mark(10..14, 1, "Group 1: year"),
        ];
        let expected = [(0, "Match".to_owned()), (1, "Group 1: year".to_owned())];
        assert_eq!(legend(&marks), expected);
        assert_eq!(legend(&marks[..1]), [(0, "Match 1".to_owned())]);
        let different = [mark(0..1, 0, "One"), mark(1..2, 0, "Two")];
        assert!(legend(&different).is_empty());
    }
}
