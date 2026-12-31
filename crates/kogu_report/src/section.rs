//! The connection between the view of a result and the views of its parts.
//!
//! Each type of a part has a module in [`crate::parts`] with a [`Section`]. The view of
//! the result owns the sections, their headers, and their heights.

use std::{marker::PhantomData, ops::Deref, sync::Arc};

use gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, Context, Entity, Pixels, Render, SharedString,
    WeakEntity, Window, px,
};
use kogu_tool::{Clipping, Part, Report};

use crate::{ReportEvent, ReportView};

/// The content of a part, such as [`kogu_tool::Text`].
pub trait Content: Sized + 'static {
    /// Returns the content if the part has the type.
    fn of(part: &Part) -> Option<&Self>;

    /// Returns the title, or an empty text.
    fn title(&self) -> SharedString;
}

/// A part of a shared report. A clone copies no content, so a background task can own one.
pub struct PartOf<T> {
    report: Arc<Report>,
    index: usize,
    content: PhantomData<fn() -> T>,
}

impl<T> Clone for PartOf<T> {
    fn clone(&self) -> Self {
        Self {
            report: self.report.clone(),
            index: self.index,
            content: PhantomData,
        }
    }
}

impl<T: Content> PartOf<T> {
    /// Returns `None` if the part has another type.
    pub fn new(report: &Arc<Report>, index: usize) -> Option<Self> {
        T::of(report.parts.get(index)?)?;
        Some(Self {
            report: report.clone(),
            index,
            content: PhantomData,
        })
    }
}

impl<T> PartOf<T> {
    /// Returns whether both are the same part of the same report.
    pub fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.report, &other.report) && self.index == other.index
    }
}

impl<T: Content> Deref for PartOf<T> {
    type Target = T;

    fn deref(&self) -> &T {
        T::of(&self.report.parts[self.index]).expect("the constructor checks the type")
    }
}

/// Sends the events of a section to the owner of the view.
#[derive(Clone)]
pub struct Host(WeakEntity<ReportView>);

impl Host {
    pub fn new(view: WeakEntity<ReportView>) -> Self {
        Self(view)
    }

    pub fn emit(&self, event: ReportEvent, cx: &mut App) {
        // A closed view has no owner that needs the event.
        let _ = self.0.update(cx, |_, cx| cx.emit(event));
    }

    /// Asks the owner to use a text in another tool.
    pub fn use_text(&self, text: impl Into<Arc<str>>, is_secret: bool, cx: &mut App) {
        let text = text.into();
        self.emit(ReportEvent::Use(Clipping::Text { text, is_secret }), cx);
    }
}

/// The row above a part. Without a content, the view shows no row.
#[derive(Default)]
pub struct Header {
    pub title: SharedString,
    /// The size or the number of rows, such as `1.2 KB, 34 lines`.
    pub info: SharedString,
    /// The controls in the order copy, save, use.
    pub actions: Vec<AnyElement>,
}

impl Header {
    pub fn is_empty(&self) -> bool {
        self.title.is_empty() && self.info.is_empty() && self.actions.is_empty()
    }
}

/// What the user finds in a section. The view prefers the first variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Findable {
    /// The filter shows some of the rows.
    Rows,
    /// The search selects a part of the text.
    Text,
}

/// The view of a part. The element of the view fills the space that it gets.
pub trait Section: Render + Sized {
    type Content: Content;

    /// Whether the part can use the height of the window. The other parts are as high as
    /// their content.
    const IS_LARGE: bool = false;

    fn new(
        part: PartOf<Self::Content>,
        host: Host,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self;

    /// Shows a new content with the same title. The section keeps the state that the user
    /// changed, such as the position and the order.
    fn update(&mut self, part: PartOf<Self::Content>, window: &mut Window, cx: &mut Context<Self>);

    fn header(&self, _window: &mut Window, _cx: &mut Context<Self>) -> Header {
        Header::default()
    }

    /// Returns the height without scrolling. The view asks only large parts.
    fn content_height(&self, _window: &Window, _cx: &App) -> Pixels {
        px(0.)
    }

    /// Returns what the user can find in the present content.
    fn findable(&self, _cx: &App) -> Option<Findable> {
        None
    }

    /// Moves the focus to the filter or to the search.
    fn find(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}

    /// Sets whether a long line continues in the next row.
    fn set_wrap(&mut self, _is_on: bool, _window: &mut Window, _cx: &mut Context<Self>) {}
}

/// A section of any type.
pub trait AnySection {
    fn update(&self, report: &Arc<Report>, index: usize, window: &mut Window, cx: &mut App);
    fn header(&self, window: &mut Window, cx: &mut App) -> Header;
    fn is_large(&self) -> bool;
    fn content_height(&self, window: &Window, cx: &App) -> Pixels;
    fn findable(&self, cx: &App) -> Option<Findable>;
    fn find(&self, window: &mut Window, cx: &mut App);
    fn set_wrap(&self, is_on: bool, window: &mut Window, cx: &mut App);
    fn view(&self) -> AnyView;
}

impl<T: Section> AnySection for Entity<T> {
    fn update(&self, report: &Arc<Report>, index: usize, window: &mut Window, cx: &mut App) {
        if let Some(part) = PartOf::new(report, index) {
            Entity::update(self, cx, |section, cx| section.update(part, window, cx));
        }
    }

    fn header(&self, window: &mut Window, cx: &mut App) -> Header {
        Entity::update(self, cx, |section, cx| section.header(window, cx))
    }

    fn is_large(&self) -> bool {
        T::IS_LARGE
    }

    fn content_height(&self, window: &Window, cx: &App) -> Pixels {
        self.read(cx).content_height(window, cx)
    }

    fn findable(&self, cx: &App) -> Option<Findable> {
        self.read(cx).findable(cx)
    }

    fn find(&self, window: &mut Window, cx: &mut App) {
        Entity::update(self, cx, |section, cx| section.find(window, cx));
    }

    fn set_wrap(&self, is_on: bool, window: &mut Window, cx: &mut App) {
        Entity::update(self, cx, |section, cx| section.set_wrap(is_on, window, cx));
    }

    fn view(&self) -> AnyView {
        self.clone().into()
    }
}

/// Creates the section of a part.
pub fn section<T: Section>(
    report: &Arc<Report>,
    index: usize,
    host: Host,
    window: &mut Window,
    cx: &mut App,
) -> Box<dyn AnySection> {
    let part = PartOf::new(report, index).expect("the caller selects the type of the part");
    Box::new(cx.new(|cx| T::new(part, host, window, cx)))
}
