//! The comparison of two texts.

use std::{borrow::Cow, collections::HashMap, ops::Range, time::Instant};

use kogu_tool::{Control, DiffLine, DiffRow, Problem};
use similar::{Algorithm, DiffOp, capture_diff_slices_deadline};
use unicode_segmentation::UnicodeSegmentation as _;

/// The largest product of the numbers of lines in a changed block for which the function
/// looks for the most similar lines. In a larger block, only lines at the same place form
/// a pair.
const ALIGNED_BLOCK: usize = 2_500;
/// The lowest similarity of a removed and an added line that form one changed line.
const PAIR_SIMILARITY: f32 = 0.4;
/// The largest number of words in a line for a comparison of the words. In a longer line,
/// only the equal start and the equal end count.
const WORDS_LIMIT: usize = 5_000;
/// The number of rows between two checks for a canceled run.
const CHECK_INTERVAL: usize = 1_024;

/// What a comparison ignores.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// Whether spaces, tabs, and the type of the line ends do not count.
    pub ignores_spaces: bool,
    /// Whether uppercase and lowercase letters are equal.
    pub ignores_case: bool,
    /// Whether empty lines do not count.
    pub ignores_blank_lines: bool,
}

/// The characters after a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// The last line of a text without a line end.
    None,
    Lf,
    CrLf,
}

/// A line of a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line<'a> {
    /// The text without the line end.
    pub text: &'a str,
    pub end: End,
}

impl Line<'_> {
    fn is_blank(self) -> bool {
        self.text.trim().is_empty()
    }
}

/// Divides a text into its lines. An empty text has no line.
pub fn split(text: &str) -> Vec<Line<'_>> {
    let lines = text.split_inclusive('\n').map(|line| {
        let Some(text) = line.strip_suffix('\n') else {
            let end = End::None;
            return Line { text: line, end };
        };
        match text.strip_suffix('\r') {
            Some(text) => Line {
                text,
                end: End::CrLf,
            },
            None => Line { text, end: End::Lf },
        }
    });
    lines.collect()
}

/// The result of a comparison.
#[derive(Debug, Default)]
pub struct Comparison {
    /// All rows. A row with one side and with `is_equal` is an ignored empty line.
    pub rows: Vec<DiffRow>,
    /// Whether the time was not sufficient for the best result.
    pub is_coarse: bool,
}

/// Compares the lines of two texts. After the deadline, the function finishes with a
/// coarse result.
///
/// # Errors
///
/// Returns a problem only if the user canceled the run.
pub fn compare(
    left: &[Line<'_>],
    right: &[Line<'_>],
    options: Options,
    deadline: Instant,
    control: &Control,
) -> Result<Comparison, Problem> {
    let left_kept = kept(left, options);
    let right_kept = kept(right, options);
    let mut names = Names::default();
    let left_names = names.lines(left, &left_kept, options);
    let right_names = names.lines(right, &right_kept, options);
    control.check()?;
    let operations =
        capture_diff_slices_deadline(Algorithm::Myers, &left_names, &right_names, Some(deadline));
    let mut rows = Rows {
        left,
        right,
        options,
        deadline,
        next_left: 0,
        next_right: 0,
        comparison: Comparison {
            is_coarse: Instant::now() >= deadline,
            ..Comparison::default()
        },
    };
    let mut block = (0..0, 0..0);
    for operation in &operations {
        control.check()?;
        let DiffOp::Equal {
            old_index,
            new_index,
            len,
        } = *operation
        else {
            block.0.end = operation.old_range().end;
            block.1.end = operation.new_range().end;
            continue;
        };
        rows.push_block(
            &left_kept[block.0.clone()],
            &right_kept[block.1.clone()],
            control,
        )?;
        for offset in 0..len {
            let left = left_kept[old_index + offset];
            let right = right_kept[new_index + offset];
            rows.push(Some(left), Some(right), true);
        }
        let (old_end, new_end) = (old_index + len, new_index + len);
        block = (old_end..old_end, new_end..new_end);
    }
    rows.push_block(&left_kept[block.0], &right_kept[block.1], control)?;
    rows.push_blank(left.len(), right.len());
    Ok(rows.comparison)
}

/// Returns the lines that count.
fn kept(lines: &[Line<'_>], options: Options) -> Vec<usize> {
    let counts = |line: &Line<'_>| !(options.ignores_blank_lines && line.is_blank());
    let lines = lines.iter().enumerate();
    lines
        .filter_map(|(index, line)| counts(line).then_some(index))
        .collect()
}

/// Returns the characters of a text that count.
fn key(text: &str, options: Options) -> Cow<'_, str> {
    let mut key = Cow::Borrowed(text);
    if options.ignores_spaces && text.contains(char::is_whitespace) {
        key = Cow::Owned(key.split_whitespace().collect());
    }
    if options.ignores_case {
        key = Cow::Owned(key.to_lowercase());
    }
    key
}

/// Gives a number to each different text. A comparison of numbers is fast.
#[derive(Default)]
struct Names<'a>(HashMap<Cow<'a, str>, u32>);

impl<'a> Names<'a> {
    fn name(&mut self, key: Cow<'a, str>) -> u32 {
        let next = u32::try_from(self.0.len()).unwrap_or(u32::MAX);
        *self.0.entry(key).or_insert(next)
    }

    fn lines(&mut self, lines: &[Line<'a>], kept: &[usize], options: Options) -> Vec<u32> {
        let names = kept
            .iter()
            .map(|index| self.name(key(lines[*index].text, options)));
        names.collect()
    }
}

/// Builds the rows from the top to the bottom.
struct Rows<'a> {
    left: &'a [Line<'a>],
    right: &'a [Line<'a>],
    options: Options,
    deadline: Instant,
    /// The first line that has no row.
    next_left: usize,
    next_right: usize,
    comparison: Comparison,
}

impl Rows<'_> {
    fn is_late(&mut self) -> bool {
        self.comparison.is_coarse |= Instant::now() >= self.deadline;
        self.comparison.is_coarse
    }

    /// Adds the ignored empty lines before two lines.
    fn push_blank(&mut self, left: usize, right: usize) {
        while self.next_left < left || self.next_right < right {
            let left = (self.next_left < left).then_some(self.next_left);
            let right = (self.next_right < right).then_some(self.next_right);
            self.push_row(left, right, true);
        }
    }

    /// Adds a row after the empty lines before it.
    fn push(&mut self, left: Option<usize>, right: Option<usize>, is_equal: bool) {
        self.push_blank(
            left.unwrap_or(self.next_left),
            right.unwrap_or(self.next_right),
        );
        self.push_row(left, right, is_equal);
    }

    fn push_row(&mut self, left: Option<usize>, right: Option<usize>, is_equal: bool) {
        let (mut left_changes, mut right_changes) = (Vec::new(), Vec::new());
        if let (Some(left), Some(right), false) = (left, right, is_equal) {
            let texts = (self.left[left].text, self.right[right].text);
            (left_changes, right_changes) =
                changes(texts.0, texts.1, self.options, Some(self.deadline));
        }
        let line = |lines: &[Line<'_>], index: usize, changes| DiffLine {
            number: index + 1,
            text: lines[index].text.to_owned(),
            changes,
        };
        self.next_left = left.map_or(self.next_left, |left| left + 1);
        self.next_right = right.map_or(self.next_right, |right| right + 1);
        self.comparison.rows.push(DiffRow {
            left: left.map(|left| line(self.left, left, left_changes)),
            right: right.map(|right| line(self.right, right, right_changes)),
            is_equal,
        });
    }

    /// Adds a block of different lines. Similar lines are in the same row.
    fn push_block(
        &mut self,
        left: &[usize],
        right: &[usize],
        control: &Control,
    ) -> Result<(), Problem> {
        let pairs = if left.is_empty() || right.is_empty() || self.is_late() {
            Vec::new()
        } else {
            let mut names = Names::default();
            let left: Vec<_> = left
                .iter()
                .map(|index| Words::new(self.left[*index].text, self.options, &mut names))
                .collect();
            let right: Vec<_> = right
                .iter()
                .map(|index| Words::new(self.right[*index].text, self.options, &mut names))
                .collect();
            if left.len() * right.len() <= ALIGNED_BLOCK {
                best_pairs(&left, &right)
            } else {
                let pairs = left.iter().zip(&right).enumerate();
                pairs
                    .filter(|(_, (left, right))| left.similarity(right) >= PAIR_SIMILARITY)
                    .map(|(index, _)| (index, index))
                    .collect()
            }
        };
        let (mut next_left, mut next_right) = (0, 0);
        let end = (left.len(), right.len());
        for (count, (left_pair, right_pair)) in pairs.into_iter().chain([end]).enumerate() {
            if count % CHECK_INTERVAL == 0 {
                control.check()?;
            }
            for index in &left[next_left..left_pair] {
                self.push(Some(*index), None, false);
            }
            for index in &right[next_right..right_pair] {
                self.push(None, Some(*index), false);
            }
            if let (Some(left), Some(right)) = (left.get(left_pair), right.get(right_pair)) {
                self.push(Some(*left), Some(*right), false);
            }
            (next_left, next_right) = (left_pair + 1, right_pair + 1);
        }
        Ok(())
    }
}

/// The words of a line for the similarity of two lines.
struct Words {
    /// The numbers and the lengths of the words in the order of the numbers.
    words: Vec<(u32, usize)>,
    length: usize,
}

impl Words {
    fn new<'a>(text: &'a str, options: Options, names: &mut Names<'a>) -> Self {
        let words = text
            .split_word_bounds()
            .filter(|word| !word.trim().is_empty());
        let mut words: Vec<_> = words
            .take(WORDS_LIMIT)
            .map(|word| (names.name(key(word, options)), word.len()))
            .collect();
        words.sort_unstable();
        let length = words.iter().map(|(_, length)| length).sum();
        Self { words, length }
    }

    /// Returns the part of the words that both lines contain, from 0 to 1.
    fn similarity(&self, other: &Self) -> f32 {
        let length = self.length + other.length;
        if length == 0 {
            return 0.0;
        }
        let (mut left, mut right) = (self.words.as_slice(), other.words.as_slice());
        let mut common = 0;
        while let ([first, left_rest @ ..], [second, right_rest @ ..]) = (left, right) {
            match first.0.cmp(&second.0) {
                std::cmp::Ordering::Less => left = left_rest,
                std::cmp::Ordering::Greater => right = right_rest,
                std::cmp::Ordering::Equal => {
                    common += first.1 + second.1;
                    (left, right) = (left_rest, right_rest);
                }
            }
        }
        common as f32 / length as f32
    }
}

/// Returns the pairs of lines with the highest sum of the similarities. The pairs do not
/// cross each other.
fn best_pairs(left: &[Words], right: &[Words]) -> Vec<(usize, usize)> {
    let width = right.len() + 1;
    let similarities: Vec<f32> = left
        .iter()
        .flat_map(|left| right.iter().map(|right| left.similarity(right)))
        .collect();
    // Each entry is the best sum for the lines from the entry to the end.
    let mut sums = vec![0.0_f32; (left.len() + 1) * width];
    for row in (0..left.len()).rev() {
        for column in (0..right.len()).rev() {
            let similarity = similarities[row * right.len() + column];
            let mut sum = sums[(row + 1) * width + column].max(sums[row * width + column + 1]);
            if similarity >= PAIR_SIMILARITY {
                sum = sum.max(similarity + sums[(row + 1) * width + column + 1]);
            }
            sums[row * width + column] = sum;
        }
    }
    let mut pairs = Vec::new();
    let (mut row, mut column) = (0, 0);
    while row < left.len() && column < right.len() {
        let similarity = similarities[row * right.len() + column];
        let rest = sums[(row + 1) * width + column + 1];
        let sum = sums[row * width + column];
        if similarity >= PAIR_SIMILARITY && similarity + rest >= sum {
            pairs.push((row, column));
            (row, column) = (row + 1, column + 1);
        } else if sums[(row + 1) * width + column] >= sums[row * width + column + 1] {
            row += 1;
        } else {
            column += 1;
        }
    }
    pairs
}

type Ranges = Vec<Range<usize>>;

/// Returns the different bytes of two lines. The parts are complete words.
fn changes(
    left: &str,
    right: &str,
    options: Options,
    deadline: Option<Instant>,
) -> (Ranges, Ranges) {
    let mut names = Names::default();
    let left_words = words(left, options, &mut names);
    let right_words = words(right, options, &mut names);
    if left_words.0.len().max(right_words.0.len()) > WORDS_LIMIT {
        return ends(&left_words, &right_words);
    }
    let operations =
        capture_diff_slices_deadline(Algorithm::Myers, &left_words.0, &right_words.0, deadline);
    let (mut left_changes, mut right_changes) = (Vec::new(), Vec::new());
    for operation in operations {
        if !matches!(operation, DiffOp::Equal { .. }) {
            add(
                &mut left_changes,
                left,
                &left_words.1[operation.old_range()],
            );
            add(
                &mut right_changes,
                right,
                &right_words.1[operation.new_range()],
            );
        }
    }
    (left_changes, right_changes)
}

/// Returns the numbers and the places of the words in a line.
fn words<'a>(text: &'a str, options: Options, names: &mut Names<'a>) -> (Vec<u32>, Ranges) {
    let words = text
        .split_word_bound_indices()
        .filter(|(_, word)| !(options.ignores_spaces && word.trim().is_empty()));
    words
        .map(|(start, word)| (names.name(key(word, options)), start..start + word.len()))
        .unzip()
}

/// Adds the place of some words. Only spaces between two places do not divide them.
fn add(changes: &mut Ranges, text: &str, words: &[Range<usize>]) {
    let ([first, ..], [.., last]) = (words, words) else {
        return;
    };
    if let Some(previous) = changes.last_mut()
        && text[previous.end..first.start].trim().is_empty()
    {
        previous.end = last.end;
        return;
    }
    changes.push(first.start..last.end);
}

/// Returns the bytes between the equal start and the equal end of two lines.
fn ends(left: &(Vec<u32>, Ranges), right: &(Vec<u32>, Ranges)) -> (Ranges, Ranges) {
    let pairs = left.0.iter().zip(&right.0);
    let start = pairs.take_while(|(left, right)| left == right).count();
    let pairs = left.0[start..]
        .iter()
        .rev()
        .zip(right.0[start..].iter().rev());
    let end = pairs.take_while(|(left, right)| left == right).count();
    let middle = |words: &Ranges| {
        let words = &words[start..words.len() - end];
        let range = words.first()?.start..words.last()?.end;
        Some(range)
    };
    let ranges = |words| Vec::from_iter(middle(words));
    (ranges(&left.1), ranges(&right.1))
}
