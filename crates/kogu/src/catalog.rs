//! The tools, the search for a tool, and the tools for a value.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
    time::Duration,
};

use gpui_kit::{App, Context, Task};
use kogu_tool::{Clipping, Group, Info, Recognition, Tool};
use kogu_ui::assets::IconName;

use crate::work;

/// The time between a typed character and the question to the tools.
const TYPING_DELAY: Duration = Duration::from_millis(50);

/// All tools in the order of the sidebar.
#[derive(Clone)]
pub struct Catalog {
    tools: Arc<[Arc<dyn Tool>]>,
}

impl Catalog {
    pub fn new(tools: Vec<Box<dyn Tool>>) -> Self {
        let tools = tools.into_iter().map(Arc::from).collect();
        Self { tools }
    }

    pub fn tools(&self) -> &[Arc<dyn Tool>] {
        &self.tools
    }

    /// Returns the tool with an identifier. The settings can contain the identifier of a
    /// tool that does not exist any more.
    pub fn find(&self, id: &str) -> Option<&Arc<dyn Tool>> {
        self.tools.iter().find(|tool| tool.info().id == id)
    }

    /// Returns the tools of a section.
    pub fn of_group(&self, group: Group) -> impl Iterator<Item = &Arc<dyn Tool>> {
        self.tools
            .iter()
            .filter(move |tool| tool.info().group == group)
    }

    /// Returns the tools that match all words of the search, as [`search`] does. An empty
    /// search returns all tools.
    pub fn search(&self, query: &str) -> Vec<(u32, &Arc<dyn Tool>)> {
        search(query, self.tools(), |tool| {
            let info = tool.info();
            Terms {
                name: info.name,
                summary: info.summary,
                keywords: info.keywords,
            }
        })
    }

    /// Asks all tools for the meaning of a value. The most certain tool is the first one.
    /// Call the function in the background.
    pub fn recognize(&self, clipping: &Clipping) -> Vec<Found> {
        let Some(clip) = clipping.as_clip() else {
            return Vec::new();
        };
        let mut found: Vec<Found> = self
            .tools
            .iter()
            .filter_map(|tool| {
                // The panic of one tool must not hide the answers of all others.
                let answer = catch_unwind(AssertUnwindSafe(|| tool.recognize(clip)));
                let recognition = answer.unwrap_or_else(|_| {
                    log::error!("{} cannot recognize a value", tool.info().id);
                    None
                })?;
                let tool = tool.clone();
                Some(Found { tool, recognition })
            })
            .collect();
        found.sort_by_key(|found| std::cmp::Reverse(found.recognition.confidence));
        found
    }
}

/// The words that find a tool or a command.
#[derive(Clone, Copy, Debug)]
pub struct Terms {
    pub name: &'static str,
    pub summary: &'static str,
    /// Lowercase words.
    pub keywords: &'static [&'static str],
}

/// Returns the items that match all words of a search, with their ranks. The best match
/// is the first one, and has the lowest rank.
pub fn search<'a, T>(
    query: &str,
    items: impl IntoIterator<Item = &'a T>,
    terms: impl Fn(&T) -> Terms,
) -> Vec<(u32, &'a T)> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let ranked = items.into_iter().filter_map(|item| {
        let terms = terms(item);
        let ranks = words.iter().map(|word| rank(terms, word));
        Some((ranks.sum::<Option<u32>>()?, item))
    });
    let mut ranked: Vec<_> = ranked.collect();
    // The sort is stable, so equal matches keep their order.
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked
}

/// Returns how well the terms match a word. A lower number is better.
fn rank(terms: Terms, word: &str) -> Option<u32> {
    let name = terms.name.to_lowercase();
    let summary = terms.summary.to_lowercase();
    let is_keyword = |matches: fn(&str, &str) -> bool| {
        let mut keywords = terms.keywords.iter();
        keywords.any(|keyword| matches(keyword, word))
    };
    let matches = [
        name.starts_with(word),
        starts_a_word(&name, word),
        is_keyword(|keyword, word| keyword == word),
        is_keyword(starts_a_word),
        starts_a_word(&summary, word),
        name.contains(word) || is_keyword(|keyword, word| keyword.contains(word)),
        summary.contains(word),
    ];
    let position = matches.iter().position(|matches| *matches)?;
    u32::try_from(position).ok()
}

fn starts_a_word(text: &str, word: &str) -> bool {
    text.match_indices(word)
        .any(|(start, _)| !text[..start].ends_with(char::is_alphanumeric))
}

/// Returns the icon of a tool.
pub fn icon_of(info: &Info) -> IconName {
    // A test checks the icons of all tools.
    IconName::find(info.icon).unwrap_or(IconName::Braces)
}

/// A tool that knows a value.
#[derive(Clone)]
pub struct Found {
    pub tool: Arc<dyn Tool>,
    pub recognition: Recognition,
}

/// Finds the tools for a value that changes. Observe the entity to get the answer.
pub struct Recognizer {
    catalog: Catalog,
    found: Vec<Found>,
    /// The end of the task discards the answer for an old value.
    asking: Option<Task<()>>,
}

impl Recognizer {
    pub fn new(catalog: Catalog) -> Self {
        Self {
            catalog,
            found: Vec::new(),
            asking: None,
        }
    }

    /// Asks for another value. The earlier answer stays until the new one arrives.
    pub fn ask(&mut self, clipping: Clipping, cx: &mut Context<Self>) {
        let answer = self.recognize(clipping, cx);
        self.asking = Some(cx.spawn(async move |this, cx| {
            let found = answer.await;
            // The page can be closed.
            let _ = this.update(cx, |this, cx| this.receive(found, cx));
        }));
        cx.notify();
    }

    /// Asks for a value that the user still types. Several calls in a short time ask the
    /// tools once. `read` returns the value after the delay.
    pub fn ask_later(
        &mut self,
        read: impl FnOnce(&App) -> Clipping + 'static,
        cx: &mut Context<Self>,
    ) {
        self.asking = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TYPING_DELAY).await;
            let answer = this.update(cx, |this, cx| this.recognize(read(cx), cx));
            let Ok(answer) = answer else { return };
            let found = answer.await;
            let _ = this.update(cx, |this, cx| this.receive(found, cx));
        }));
        cx.notify();
    }

    fn recognize(&self, clipping: Clipping, cx: &App) -> impl Future<Output = Vec<Found>> + use<> {
        let catalog = self.catalog.clone();
        let answer = work::perform(move || catalog.recognize(&clipping), cx);
        // `Catalog::recognize` handles the panic of a tool.
        async move { answer.await.unwrap_or_default() }
    }

    fn receive(&mut self, found: Vec<Found>, cx: &mut Context<Self>) {
        self.found = found;
        self.asking = None;
        cx.notify();
    }

    /// Forgets the value.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.found.clear();
        self.asking = None;
        cx.notify();
    }

    /// Returns the tools for the value. The most certain tool is the first one.
    pub fn found(&self) -> &[Found] {
        &self.found
    }

    /// Returns whether the tools did not answer yet.
    pub fn is_asking(&self) -> bool {
        self.asking.is_some()
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext as _, TestAppContext};
    use kogu_tool::{Clip, Confidence, Control, Field, Input, Problem, Report};

    use super::*;
    use crate::work::Held;

    struct Pretend {
        info: &'static Info,
        confidence: Option<Confidence>,
    }

    impl Tool for Pretend {
        fn info(&self) -> &'static Info {
            self.info
        }

        fn fields(&self, _: &Input) -> Vec<Field> {
            vec![Field::line("value", "Value")]
        }

        fn run(&self, _: &Input, _: &Control) -> Result<Report, Problem> {
            Ok(Report::new())
        }

        fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
            assert!(self.info.id != "broken", "the tool is wrong");
            let Clip::Text(text) = clip else { return None };
            let input = Input::new("").with("value", text);
            Some(Recognition::new(self.confidence?, "A value", input))
        }
    }

    const fn info(id: &'static str, name: &'static str, summary: &'static str) -> Info {
        Info {
            id,
            name,
            summary,
            group: Group::Data,
            keywords: &["token", "jwt"],
            icon: "braces",
            contacts: None,
        }
    }

    const JSON: Info = Info {
        keywords: &["pretty"],
        ..info("json", "JSON and YAML", "Format structured data")
    };
    const TOKEN: Info = info("token", "Web Token", "Decode JSON tokens");
    const HASH: Info = Info {
        keywords: &["sha"],
        group: Group::Security,
        ..info("hash", "Checksum", "Hash a file")
    };
    const BROKEN: Info = Info {
        keywords: &[],
        ..info("broken", "Broken", "Do nothing")
    };

    fn catalog() -> Catalog {
        let tool = |info: &'static Info, confidence| -> Box<dyn Tool> {
            Box::new(Pretend { info, confidence })
        };
        Catalog::new(vec![
            tool(&JSON, Some(Confidence::Possible)),
            tool(&TOKEN, Some(Confidence::Certain)),
            tool(&BROKEN, None),
            tool(&HASH, Some(Confidence::Possible)),
        ])
    }

    fn ids(tools: &[Arc<dyn Tool>]) -> Vec<&'static str> {
        tools.iter().map(|tool| tool.info().id).collect()
    }

    #[test]
    fn the_search_prefers_the_start_of_a_word_in_the_name() {
        let catalog = catalog();
        let search = |query: &str| {
            let tools = catalog.search(query).into_iter();
            ids(&tools.map(|(_, tool)| tool.clone()).collect::<Vec<_>>())
        };
        assert_eq!(search(" "), ["json", "token", "broken", "hash"]);
        assert_eq!(search("Json"), ["json", "token"]);
        assert_eq!(search("jwt"), ["token"]);
        assert_eq!(search("ha"), ["hash"]);
        assert_eq!(search("json web"), ["token"]);
        assert_eq!(
            search("oken"),
            ["token", "broken"],
            "equal ranks keep the order"
        );
        assert_eq!(search("json missing"), Vec::<&str>::new());
    }

    #[test]
    fn a_tool_is_in_its_group() {
        let catalog = catalog();
        let tools: Vec<_> = catalog.of_group(Group::Security).cloned().collect();
        assert_eq!(ids(&tools), ["hash"]);
        assert!(catalog.find("removed").is_none());
    }

    #[test]
    fn the_most_certain_tool_is_first_and_a_panic_hides_only_its_tool() {
        let found = catalog().recognize(&Clipping::text(" a "));
        let tools: Vec<_> = found.iter().map(|found| found.tool.info().id).collect();
        assert_eq!(tools, ["token", "json", "hash"]);
        assert_eq!(found[0].recognition.input.text("value"), "a");
        assert!(catalog().recognize(&Clipping::text("  ")).is_empty());
    }

    #[gpui_kit::test]
    fn the_answer_for_an_old_value_disappears(cx: &mut TestAppContext) {
        let held = cx.update(Held::install);
        let recognizer = cx.new(|_| Recognizer::new(catalog()));
        for text in ["old", "new"] {
            recognizer.update(cx, |this, cx| this.ask(Clipping::text(text), cx));
        }
        assert!(held.run_next());
        cx.run_until_parked();
        assert!(recognizer.read_with(cx, |this, _| this.found().is_empty() && this.is_asking()));
        assert!(held.run_next());
        cx.run_until_parked();
        recognizer.read_with(cx, |this, _| {
            assert!(!this.is_asking());
            assert_eq!(this.found()[0].recognition.input.text("value"), "new");
        });
        recognizer.update(cx, |this, cx| {
            this.ask(Clipping::text("late"), cx);
            this.clear(cx);
        });
        assert!(held.run_next());
        cx.run_until_parked();
        assert!(recognizer.read_with(cx, |this, _| this.found().is_empty()));
    }
}
