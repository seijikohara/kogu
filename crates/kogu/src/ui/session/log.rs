//! The events of a tool, without the window.

use std::{collections::VecDeque, sync::Arc, time::SystemTime};

use jiff::{Timestamp, tz::TimeZone};
use kogu_tool::{Direction, Event, Report};

/// The highest number of the events in the list. The oldest events disappear first.
pub const LIMIT: usize = 10_000;

/// An event in the list.
pub struct Entry {
    /// Identifies the event. The numbers have no gap.
    pub number: u64,
    pub time: SystemTime,
    pub direction: Direction,
    pub title: String,
    pub detail: String,
    pub content: Arc<Report>,
    /// The title and the detail in lower case, for the filter.
    text: String,
}

/// What a change did to the shown events.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Change {
    /// The number of the new rows at the end.
    pub added: usize,
    /// The number of the rows that disappeared at the start.
    pub removed: usize,
}

/// The last events, and the part of them that matches the filter.
#[derive(Default)]
pub struct Log {
    entries: VecDeque<Entry>,
    /// The number of the next event.
    next: u64,
    removed: u64,
    filter: String,
    /// The numbers of the matching events, in rising order.
    shown: VecDeque<u64>,
}

impl Log {
    /// Adds events. `lost` is the number of the events before them that nobody kept.
    pub fn add(&mut self, events: impl IntoIterator<Item = Event>, lost: u64) -> Change {
        let mut change = Change::default();
        self.removed += lost;
        for event in events {
            let entry = Entry {
                number: self.next,
                time: event.time,
                direction: event.direction,
                text: format!("{}\n{}", event.title, event.detail).to_lowercase(),
                title: event.title,
                detail: event.detail,
                content: Arc::new(event.content),
            };
            self.next += 1;
            if entry.text.contains(&self.filter) {
                self.shown.push_back(entry.number);
                change.added += 1;
            }
            self.entries.push_back(entry);
            if self.entries.len() > LIMIT
                && let Some(oldest) = self.entries.pop_front()
            {
                self.removed += 1;
                if self.shown.front() == Some(&oldest.number) {
                    self.shown.pop_front();
                    change.removed += 1;
                }
            }
        }
        change
    }

    /// Shows only the events whose title or detail contains the text, in any case.
    pub fn filter(&mut self, text: &str) {
        self.filter = text.trim().to_lowercase();
        let matching = self
            .entries
            .iter()
            .filter(|entry| entry.text.contains(&self.filter));
        self.shown = matching.map(|entry| entry.number).collect();
    }

    /// Removes all events. The filter stays.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.shown.clear();
        self.removed = 0;
    }

    /// Returns the number of all events in the list.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns the number of the rows.
    pub fn rows(&self) -> usize {
        self.shown.len()
    }

    /// Returns the number of the old events that the list does not contain any more.
    pub fn removed(&self) -> u64 {
        self.removed
    }

    /// Returns an event by its number.
    pub fn get(&self, number: u64) -> Option<&Entry> {
        let first = self.entries.front()?.number;
        let index = usize::try_from(number.checked_sub(first)?).ok()?;
        self.entries.get(index)
    }

    /// Returns the event in a row.
    pub fn at(&self, row: usize) -> Option<&Entry> {
        self.get(*self.shown.get(row)?)
    }

    /// Returns the row of an event, or `None` if the filter hides it.
    pub fn row(&self, number: u64) -> Option<usize> {
        self.shown.binary_search(&number).ok()
    }

    /// Returns the event in the last row.
    pub fn last(&self) -> Option<&Entry> {
        self.at(self.rows().checked_sub(1)?)
    }

    /// Returns a line with the time, the direction, and the title for each row.
    pub fn text(&self) -> String {
        let lines = (0..self.rows())
            .filter_map(|row| self.at(row))
            .map(|entry| {
                let title = entry.title.replace(['\n', '\t'], " ");
                let direction = direction_name(entry.direction);
                format!("{}\t{direction}\t{title}\n", clock_seconds(entry.time))
            });
        lines.collect()
    }
}

/// Returns the name of a direction, for VoiceOver and for a copy.
pub fn direction_name(direction: Direction) -> &'static str {
    match direction {
        Direction::Received => "Received",
        Direction::Sent => "Sent",
        Direction::State => "State",
        Direction::Failed => "Failed",
    }
}

/// Returns the time of the day in the time zone of this Mac, such as `10:42:07`.
pub fn clock_seconds(time: SystemTime) -> String {
    clock(time, "%H:%M:%S")
}

/// Returns the time of the day without the seconds, such as `10:42`.
pub fn clock_minutes(time: SystemTime) -> String {
    clock(time, "%H:%M")
}

fn clock(time: SystemTime, format: &str) -> String {
    // Only a time thousands of years away has no timestamp.
    Timestamp::try_from(time).map_or_else(
        |_| String::from("unknown time"),
        |time| {
            let time = time.to_zoned_datetime(TimeZone::system());
            time.strftime(format).to_string()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(titles: &[&str]) -> Vec<Event> {
        let event = |title: &&str| Event::new(Direction::Received, *title).detail("5 bytes");
        titles.iter().map(event).collect()
    }

    fn titles(log: &Log) -> Vec<&str> {
        (0..log.rows())
            .filter_map(|row| log.at(row))
            .map(|entry| entry.title.as_str())
            .collect()
    }

    #[test]
    fn the_oldest_events_disappear_after_the_limit() {
        let mut log = Log::default();
        let numbers: Vec<String> = (0..LIMIT + 5).map(|number| number.to_string()).collect();
        let numbers: Vec<&str> = numbers.iter().map(String::as_str).collect();
        let change = log.add(events(&numbers), 2);
        let expected = Change {
            added: LIMIT + 5,
            removed: 5,
        };
        assert_eq!(change, expected);
        assert_eq!((log.len(), log.rows(), log.removed()), (LIMIT, LIMIT, 7));
        assert!(log.get(4).is_none());
        assert_eq!(log.get(5).unwrap().title, "5");
        assert_eq!(log.row(5), Some(0));
        assert_eq!(log.last().unwrap().title, "10004");
        log.clear();
        assert!(log.is_empty());
        assert_eq!(log.removed(), 0);
        // The numbers continue, so an old selection never finds a new event.
        log.add(events(&["new"]), 0);
        assert!(log.get(5).is_none());
        assert_eq!(log.last().unwrap().number, 10_005);
    }

    #[test]
    fn the_filter_reads_the_title_and_the_detail() {
        let mut log = Log::default();
        log.add(events(&["POST /orders", "GET /"]), 0);
        log.filter(" post ");
        assert_eq!(titles(&log), ["POST /orders"]);
        let change = log.add(events(&["GET /1", "Post /2"]), 0);
        assert_eq!((change.added, change.removed), (1, 0));
        assert_eq!(titles(&log), ["POST /orders", "Post /2"]);
        assert_eq!(log.row(3), Some(1));
        assert_eq!(log.row(2), None);
        log.filter("BYTES");
        assert_eq!(log.rows(), 4);
        log.filter("none");
        assert!(log.last().is_none());
    }

    #[test]
    fn the_copy_has_one_line_for_each_event() {
        let mut log = Log::default();
        log.add(events(&["one\ntwo"]), 0);
        let text = log.text();
        let parts: Vec<&str> = text.trim_end().split('\t').collect();
        assert_eq!(parts[1..], ["Received", "one two"]);
        assert_eq!(parts[0].len(), "10:42:07".len());
        assert_eq!(text.lines().count(), 1);
    }
}
