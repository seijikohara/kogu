//! Stops a filter that needs too many steps, too much time, or too much memory.
//!
//! The library runs a filter to its end, and a filter of the user can have no end. The
//! module `protect` puts calls of the functions below into the filter.

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use jaq_core::{
    Cv, DataT, Exn, ValXs,
    box_iter::box_once,
    data::HasLut,
    native::{Fun, run, v},
};
use jaq_json::{Num, Val};
use jaq_std::ValT as _;
use kogu_tool::{Control, Problem, format as texts};

use super::{super::problem, convert::to_value};
use crate::{json, stack::STACK_SIZE};

/// The name of the filter that counts a step. A name with a space cannot occur in a query.
pub const STEP: &str = "kogu step";
/// The name of the filter that checks the complete size of a value.
pub const SIZE: &str = "kogu size";
/// The name of the filter that multiplies its two arguments.
pub const MULTIPLY: &str = "kogu multiply";

/// The highest number of steps. A list of all steps needs some hundred megabytes.
pub const MAX_STEPS: usize = 10_000_000;
/// The highest duration. A longer filter has usually no end.
const MAX_TIME: Duration = Duration::from_secs(10);
/// The number of steps between two checks of the time and of the depth.
const STEPS_PER_CHECK: usize = 1_000;
/// The part of the stack in bytes that a filter can use. The rest is for the functions
/// between two steps.
const MAX_STACK: usize = STACK_SIZE / 4 * 3;
/// The highest number of bytes in a text, and of entries in a list or an object.
const MAX_LENGTH: usize = 100_000_000;
/// The highest number of values in a value that becomes a text.
const MAX_VALUES: usize = 10_000_000;
/// The highest number of lists and objects inside each other. The library calls itself for
/// each level.
const MAX_LEVELS: usize = 10_000;
/// The number of values that a check of the depth visits. A chain with too many levels needs
/// more than one value for each level.
const VALUES_PER_CHECK: usize = 3 * MAX_LEVELS;
/// The highest number of bits of a whole number. A multiplication can double the number.
const MAX_BITS: u64 = 100_000;

/// The reason why a filter had to stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    Canceled,
    Steps,
    Time,
    Recursion,
    Size,
}

/// The state of a running filter.
#[derive(Debug)]
pub struct Guard<'a> {
    control: &'a Control,
    max_steps: usize,
    start: Instant,
    stack: usize,
    steps: Cell<usize>,
    last_visit: Cell<usize>,
    stop: Cell<Option<Stop>>,
}

/// The types of the library, with the guard as the data of the filters.
#[derive(Debug)]
pub enum Guarded {}

impl DataT for Guarded {
    type V<'a> = Val;
    type Data<'a> = Data<'a>;
}

/// The data of the filters.
#[derive(Clone)]
pub struct Data<'a> {
    /// The compiled filter.
    pub table: &'a jaq_core::Lut<Guarded>,
    /// The state.
    pub guard: &'a Guard<'a>,
}

impl<'a> HasLut<'a, Guarded> for Data<'a> {
    fn lut(&self) -> &'a jaq_core::Lut<Guarded> {
        self.table
    }
}

impl<'a> Guard<'a> {
    /// Starts the clock.
    pub fn new(control: &'a Control, max_steps: usize) -> Self {
        Self {
            control,
            max_steps,
            start: Instant::now(),
            stack: stack_address(),
            steps: Cell::new(0),
            last_visit: Cell::new(0),
            stop: Cell::new(None),
        }
    }

    /// Returns the problem for the user, or `None` if the guard did not stop the filter.
    pub fn problem(&self) -> Option<Problem> {
        let (message, hint) = match self.stop.get()? {
            Stop::Canceled => return Some(Problem::canceled()),
            Stop::Steps => (
                format!(
                    "The filter needs more than {} steps.",
                    texts::number(self.max_steps as u64)
                ),
                "Limit the number of results, such as limit(100; …).",
            ),
            Stop::Time => (
                format!("The filter needs more than {}.", texts::duration(MAX_TIME)),
                "Check the condition of a loop, or use a smaller content.",
            ),
            Stop::Recursion => (
                "The filter calls itself too often.".to_owned(),
                "Check the condition that ends the recursion.",
            ),
            Stop::Size => (
                "A value of the filter becomes too large.".to_owned(),
                "Check the number of repetitions in the filter.",
            ),
        };
        Some(problem(message).hint(hint))
    }

    /// Counts a step with its current value.
    fn step(&self, value: &Val) -> Result<(), Stop> {
        let steps = self.steps.get() + 1;
        self.steps.set(steps);
        if steps > self.max_steps {
            return Err(Stop::Steps);
        }
        // The stack grows to lower addresses.
        if self.stack.saturating_sub(stack_address()) > MAX_STACK {
            return Err(Stop::Recursion);
        }
        if length(value) > MAX_LENGTH {
            return Err(Stop::Size);
        }
        if steps.is_multiple_of(STEPS_PER_CHECK) {
            if self.control.is_canceled() {
                return Err(Stop::Canceled);
            }
            if self.start.elapsed() > MAX_TIME {
                return Err(Stop::Time);
            }
        }
        // Most steps have a small value, so the count starts again only after a list or an
        // object.
        let is_nested = matches!(value, Val::Arr(_) | Val::Obj(_));
        if is_nested && steps - self.last_visit.get() >= STEPS_PER_CHECK {
            self.last_visit.set(steps);
            if !visit(value, VALUES_PER_CHECK, MAX_LEVELS).is_flat {
                return Err(Stop::Size);
            }
        }
        Ok(())
    }

    /// Returns whether a value can become a text.
    pub fn is_small(&self, value: &Val) -> bool {
        let visited = visit(value, MAX_VALUES, MAX_LEVELS);
        if !visited.is_complete || !visited.is_flat {
            self.stop.set(Some(Stop::Size));
        }
        visited.is_complete && visited.is_flat
    }

    /// Returns true to a filter, or stops the complete filter. The operator `try` does not
    /// catch the stop.
    fn answer<'v>(&self, result: Result<(), Stop>) -> ValXs<'v, Val> {
        box_once(match result {
            Ok(()) => Ok(Val::Bool(true)),
            Err(stop) => {
                self.stop.set(Some(stop));
                Err(Exn::halt(1))
            }
        })
    }
}

/// Returns the native filters of the module.
pub fn filters() -> impl Iterator<Item = Fun<Guarded>> {
    let filters: [jaq_core::native::Filter<jaq_core::RunPtr<Guarded>>; 4] = [
        (STEP, v(0), |cv: Cv<Guarded>| {
            let guard = cv.0.data().guard;
            guard.answer(guard.step(&cv.1))
        }),
        (SIZE, v(0), |cv| {
            let guard = cv.0.data().guard;
            let is_small = guard.is_small(&cv.1);
            guard.answer(is_small.then_some(()).ok_or(Stop::Size))
        }),
        (MULTIPLY, v(2), |mut cv| {
            let guard = cv.0.data().guard;
            let right = cv.0.pop_var();
            let left = cv.0.pop_var();
            if is_large_product(&left, &right) || is_large_product(&right, &left) {
                return guard.answer(Err(Stop::Size));
            }
            box_once((left * right).map_err(Exn::from))
        }),
        ("fromjson", v(0), |cv| {
            // The reader of the crate has a limit for the levels, and it keeps the digits.
            let guard = cv.0.data().guard;
            let result = cv.1.try_as_utf8_bytes().and_then(|bytes| {
                let text = String::from_utf8_lossy(bytes);
                json::read(&text, guard.control)
                    .map(|json| to_value(&json.root))
                    .map_err(|problem| jaq_core::Error::str(problem.message))
            });
            box_once(result.map_err(Exn::from))
        }),
    ];
    filters.into_iter().map(|filter| run::<Guarded>(filter))
}

/// Returns whether a product needs too much memory.
fn is_large_product(value: &Val, factor: &Val) -> bool {
    match (value, factor) {
        (Val::TStr(_) | Val::BStr(_), Val::Num(Num::BigInt(_))) => true,
        (Val::TStr(_) | Val::BStr(_), Val::Num(Num::Int(times))) => {
            let times = usize::try_from(*times).unwrap_or(0);
            length(value).saturating_mul(times) > MAX_LENGTH
        }
        (Val::Num(Num::BigInt(number)), Val::Num(_)) => number.bits() > MAX_BITS,
        _ => false,
    }
}

/// Returns the number of bytes or entries directly in a value.
fn length(value: &Val) -> usize {
    match value {
        Val::TStr(bytes) | Val::BStr(bytes) => bytes.len(),
        Val::Arr(items) => items.len(),
        Val::Obj(members) => members.len(),
        _ => 0,
    }
}

/// What a visit of the values inside a value found.
struct Visited {
    /// Whether the visit reached all values.
    is_complete: bool,
    /// Whether no visited value is too deep.
    is_flat: bool,
}

/// Visits a limited number of values. The last entry of a list comes first, so the visit
/// follows a chain of values quickly.
fn visit(value: &Val, max_values: usize, max_levels: usize) -> Visited {
    let mut open = vec![(value, 0)];
    let mut rest = max_values;
    while let Some((value, level)) = open.pop() {
        let size = length(value);
        // The bytes of a text count as values of eight bytes.
        let weight = match value {
            Val::TStr(_) | Val::BStr(_) => size / 8,
            _ => size,
        };
        if weight > rest {
            return Visited {
                is_complete: false,
                is_flat: true,
            };
        }
        rest -= weight;
        if level > max_levels {
            return Visited {
                is_complete: false,
                is_flat: false,
            };
        }
        match value {
            Val::Arr(items) => open.extend(items.iter().map(|item| (item, level + 1))),
            Val::Obj(members) => open.extend(members.values().map(|item| (item, level + 1))),
            _ => {}
        }
    }
    Visited {
        is_complete: true,
        is_flat: true,
    }
}

/// Returns an address in the current part of the stack.
#[inline(never)]
fn stack_address() -> usize {
    let marker = 0_u8;
    std::ptr::from_ref(std::hint::black_box(&marker)) as usize
}
