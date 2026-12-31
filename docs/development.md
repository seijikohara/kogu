# Development of Kogu

The document is for developers who change the app. [Contribute to Kogu](../CONTRIBUTING.md) describes the build, the crates, and the steps to add a tool.

## The way of a value

```mermaid
flowchart TD
    paste["Paste, drop, or Open in Kogu"] --> clipping["Clipping: text, paths, or picture"]
    clipping --> recognize["Tool::recognize of all tools"]
    recognize -- "The user selects a tool" --> fields["Tool::fields"]
    fields --> input["Input: the values of the fields"]
    input -- "A change or a click" --> run["Tool::run"]
    run --> result["Report or Problem"]
    result -- "The user corrects a field" --> input
    result -- "Use in…" --> next["The value as a new Clipping"]
    next -- "The user selects the next tool" --> fields
```

1. **Value:** The start page turns each value into a `Clipping`. The value comes from the clipboard, from a drop, from Finder, or from the service **Open in Kogu**.
2. **Recognition:** `catalog.rs` asks all tools. Each tool returns a description and a `Confidence`, and the start page sorts the tools by the confidence.
3. **Fields:** The page of the tool puts the value into the field that the tool names. A tool can show other fields after a change of a value.
4. **Run:** `runner.rs` runs the tool. The `Trigger` of the tool decides whether a change or a click starts the run.
5. **Result:** The tool returns a `Report` with typed parts, such as facts, tables, and texts. `kogu_report` draws the parts, and a tool contains no code for the window.
6. **Next tool:** **Use in…** opens the search with a value of the result. The search shows the tools that recognize the value before the tools that only accept the value.

The trail above the page keeps the last 8 tools with their values. The app keeps the trail only in the memory.

### Delays

| Delay | Value | Reason |
| --- | --- | --- |
| Before the recognition of typed text | 50 ms | One recognition covers several keys. |
| Before a run after a change | 150 ms | One run covers several keys. |
| Before the page shows a running tool | 300 ms | A short run causes no flicker. |
| Between two updates of the progress | 100 ms | The page reads the progress at an interval, so a tool can report each small step. |

## Threads

The main thread draws the window. A function of a tool that needs more than some milliseconds therefore runs on another thread:

| Thread | Work |
| --- | --- |
| Main thread | `info`, `modes`, `fields`, `trigger`, `receive`, and `example` |
| One thread for each job, from `work.rs` | `recognize`, `run`, `start`, and `check_removal` |
| One thread with a stack of 256 MB, from `kogu_data` | Structured Data, because a document can contain many levels |
| Two threads for the network, from `kogu_network` | The connections of all network tools |

- **Stack:** A thread from `work.rs` has a stack of 8 MB. The threads of GPUI have only 512 KB, and a parser with recursion can need more.
- **Errors in a tool:** A panic ends only the thread of the job. The page then shows a problem, and the app continues.
- **Cancellation:** A new run cancels the previous run through `Control`. A tool stops at the next call of `Control::check`, so each long loop needs the call.
- **Sessions:** A connection or a file watch sends each `Event` through an `EventSink`. The page collects the events for 50 ms before it draws them.
- **Regular expressions:** A search has a time limit of 800 ms, because some patterns need more time than a user can wait.

## Update the external data

The tool MAC Address reads the names of the manufacturers from `crates/kogu_reference/data/vendors.bin`. The file contains the registries of the IEEE, so the app needs no network access for a name.

1. Download the three registries, and build the table:

   ```sh
   folder="$(mktemp -d)"
   curl --fail --output "$folder/oui.csv" https://standards-oui.ieee.org/oui/oui.csv
   curl --fail --output "$folder/mam.csv" https://standards-oui.ieee.org/oui28/mam.csv
   curl --fail --output "$folder/oui36.csv" https://standards-oui.ieee.org/oui36/oui36.csv
   script/vendor-table "$folder"
   ```

2. Run `cargo test -p kogu_reference`.
3. Commit `crates/kogu_reference/data/vendors.bin`.

- **Server:** The server of the IEEE rejects a request that pretends to come from a browser. Use `curl` without a changed user agent.
- **Names:** The script removes legal forms, such as "Inc.", and omits the entries with a private owner.
- **Layout:** The comment at the start of the script describes the bytes of the file.

## Render the images

```sh
cargo run -p kogu --example screenshots -- docs/images
```

- **Files:** The example writes one image for the light appearance and one image for the dark appearance of each scene.
- **One scene:** Add the name of a scene, such as `json`, after the folder.
- **Data:** The example draws the real views of the app without a window on the screen. The values are invented, so an image contains no data of your Mac.
- **Permission:** The example needs no permission for screen recording.

Other examples render the views for a visual check:

| Command | Images |
| --- | --- |
| `cargo run -p kogu --example shell -- /tmp/images` | The start page, the search, and the pages with invented tools |
| `cargo run -p kogu --example sessions -- /tmp/images` | A connection and the hex editor |
| `cargo run -p kogu_form --example form -- /tmp/images` | All kinds of fields |
| `cargo run -p kogu_report --example report -- /tmp/images` | All parts of a result |

## Measure the app

Measure the build of `script/bundle`, because users run the same build.

1. Quit the installed Kogu. A second Kogu with the same bundle identifier only activates the first.
2. Build and open the app:

   ```sh
   script/bundle
   open target/bundle/Kogu.app
   ```

3. Measure the app:

   | Value | Command |
   | --- | --- |
   | Memory | `footprint kogu` |
   | CPU time since the start | `ps -o cputime= -p "$(pgrep -x kogu)"` |
   | Size of the app | `du -sh target/bundle/Kogu.app` |

4. For the CPU time of an interval, read the value before and after the interval, and calculate the difference.
5. Write down the version of Kogu, the model of the Mac, the version of macOS, and the open tool. Results with other conditions are not comparable.
