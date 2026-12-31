# Contribute to Kogu

The document is for Rust developers who want to change Kogu.

- **Language:** Kogu is a native macOS app, written in Rust.
- **User interface:** [GPUI](https://gpui.rs) draws the window on the GPU.
- **Tools:** A tool describes its fields and its result, and the window draws both. The code of a tool therefore needs no window.
- **Data:** The user defaults of macOS keep the settings. The app never writes a value or a result to the disk without a command of the user.

[Development](docs/development.md) describes the way of a value through the app, the threads, the external data, the images, and the measurements.

## Build from source

You need [rustup](https://rustup.rs) and the Xcode Command Line Tools. `rust-toolchain.toml` selects the Rust version.

| Task | Command |
| --- | --- |
| Run the app | `cargo run --release` |
| Build `target/bundle/Kogu.app` | `script/bundle` |
| Run the tests of all crates | `cargo test --workspace` |
| Run the tests of one crate | `cargo test -p kogu_text` |
| Run the linter | `cargo clippy --workspace --all-targets --all-features -- -D warnings` |
| Check the documentation of the code | `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` |
| Format the code | `cargo fmt --all` |
| Render the images of the documentation | `cargo run -p kogu --example screenshots -- docs/images` |

- **Approval:** A build on your own Mac needs no approval.
- **Missing tools:** If the build fails with `xcrun: error: invalid active developer path`, run `xcode-select --install`.

## Source code

The workspace separates the tools from the window:

| Crate | Content | Rule |
| --- | --- | --- |
| `kogu_tool` | The interface between a tool and the window: `Tool`, `Field`, `Input`, `Report`, and `Problem` | No dependency on another crate of the workspace |
| `kogu_data` | Structured Data | No dependency on GPUI |
| `kogu_table` | SQL, Table, and Test Data | No dependency on GPUI |
| `kogu_encode` | The tools of the group Encode | No dependency on GPUI |
| `kogu_text` | The tools of the group Text | No dependency on GPUI |
| `kogu_security` | JSON Web Token, Certificate, Hash, Password Hash, and Password | No dependency on GPUI |
| `kogu_keys` | RSA, SSH Key, and OpenPGP Key | No dependency on GPUI |
| `kogu_numbers` | The tools of the group Numbers and time | No dependency on GPUI |
| `kogu_network` | HTTP Request, WebSocket, Webhook Receiver, DNS, and TLS Certificate | The only crate that uses the network |
| `kogu_reference` | Subnet, IP Address, MAC Address, HTTP Status, and MIME Type | No network access |
| `kogu_files` | The tools for files, folders, and disks | No dependency on GPUI |
| `kogu_images` | Image and QR Code | No dependency on GPUI |
| `kogu_macos` | The clipboard for secrets, the Trash, the user defaults, the services, the pressed key, and the image formats of macOS | All `unsafe` code of the app |
| `kogu_ui` | The colors, the icons, and the shared elements of the window | No code for one tool |
| `kogu_form` | Draws the fields of a tool | No code for one tool |
| `kogu_report` | Draws the result of a tool, and copies and saves results | No code for one tool |
| `kogu` | The app: window, start page, search, trail, sessions, hex editor, and settings | The list of all tools is in `src/lib.rs`. |

```mermaid
flowchart TD
    app["kogu"]
    draw["kogu_form, kogu_report"]
    ui["kogu_ui"]
    tools["Crates with tools"]
    macos["kogu_macos"]
    interface["kogu_tool"]
    app --> draw
    app --> tools
    app --> macos
    draw --> ui
    draw --> interface
    ui --> interface
    tools --> interface
    tools -- "kogu_files, kogu_images" --> macos
    draw -- "kogu_report" --> macos
```

### Files

| Path | Content |
| --- | --- |
| `crates/kogu_tool/src/tool.rs` | The trait `Tool`, and `Trigger`, which decides when the tool runs |
| `crates/kogu_tool/src/info.rs` | The description of a tool, and the groups of the sidebar |
| `crates/kogu_tool/src/testing.rs` | The checks that apply to all tools |
| `crates/kogu/src/catalog.rs` | The search for a tool, and the tools for a value |
| `crates/kogu/src/runner.rs` | Runs a tool, and stops the previous run |
| `crates/kogu/src/work.rs` | The threads for the tools |
| `crates/kogu/src/actions.rs` | The commands, the keys, and the menus |
| `crates/kogu/src/ui/commands.rs` | The names of the commands in the search and in the list of the keys |
| `crates/kogu/src/ui` | Draws the window |
| `crates/kogu/src/ui/repeats.rs` | Decides which repeats of a held key have an effect |
| `crates/kogu/tests/window` | Operates the window like a user, with invented tools and with all tools of the app |
| `crates/kogu_files/src/removal.rs` | Moves files to the Trash after a second check |
| `crates/kogu_ui/src/assets.rs` | The icons of the app |
| `crates/kogu_reference/data/vendors.bin` | The table of the manufacturers for the tool MAC Address |
| `script/bundle` | Creates and signs the app bundle |
| `script/third-party-licenses` | Collects the licenses of the dependencies for the app bundle |
| `script/vendor-table` | Builds the table of the manufacturers from the registries of the IEEE |
| `.github/workflows/ci.yml` | Checks each pull request and each commit on `develop` |
| `.github/workflows/build.yml` | Tests a commit, and builds the app bundle for `nightly.yml` and `release.yml` |
| `.github/workflows/nightly.yml` | Replaces the nightly build |
| `.github/workflows/release.yml` | Publishes a release |

### Add a tool

1. Select the crate with the related tools, and create a module for the tool.
2. Describe the tool in a constant `INFO` of the type `Info`:

   | Field | Content |
   | --- | --- |
   | `id` | The name in the settings, with lowercase letters, digits, and hyphens. Never change the value after a release. |
   | `name` and `summary` | The texts for the user. The summary starts with a capital letter, and has no period at the end. |
   | `group` | The section of the sidebar |
   | `keywords` | Other lowercase words that find the tool |
   | `icon` | The name of a [Lucide](https://lucide.dev/icons) icon |
   | `contacts` | The servers that the tool contacts, or `None` for a tool without network access |

3. Implement the trait `Tool`:

   | Function | Purpose |
   | --- | --- |
   | `modes` and `fields` | Return the modes, and the fields for the present values. |
   | `trigger` | Returns `Live` for a calculation, or `Request` for a server and for a long task. |
   | `run` | Returns a `Report` or a `Problem`. Call `Control::check` in each long loop. |
   | `recognize` | Tells the start page what a pasted value is. The function needs some milliseconds at most. |
   | `receive` | Selects the field for a text from another tool. The default is the first required text of the first mode. |
   | `example` | Returns invented values for each mode. |

4. Add the tool to the function `tools` in the `lib.rs` of the crate. The order in the function is the order in the sidebar.
5. If `crates/kogu_ui/src/assets.rs` does not contain the icon, add the icon to the list `icons!`.
6. Write tests for the results, the problems, and the recognition. `kogu_tool::testing::run` runs the tool as the window does.
7. Run the tests of the crate and of the crate `kogu`:

   | Test | Check |
   | --- | --- |
   | `kogu_tool::testing::check` in the crate of the tool | The description, the fields, the examples, and the behavior with unusual texts |
   | The tests in `crates/kogu/src/lib.rs` | The icon exists, and no other tool has the same `id`. |
   | The tests in `crates/kogu/tests/window/real.rs` | The window opens the tool, and shows the example of each mode. |

8. Add the tool to the [user guide](docs/guide.md) and to the table in the [README](README.md#tools).

### Rules for a change

#### Tools

- **Network access only after a click:** A tool that contacts a server uses `Trigger::Request` or `Trigger::Session`, and names the servers in `contacts`.
- **No storage of values:** The input can be a secret. Never write a value to a log or to the disk, and never add a value to a panic message.
- **Marks for secrets:** Call `secret()` for a password or a private key in a report. The mark hides the value, protects the copy, and limits the permissions of a saved file.
- **Limits:** Limit the size of the input and of the result with a named constant. Explain the limit in the problem.
- **Next step in each problem:** Describe the cause in plain words, and tell the user in the `hint` what to do.
- **Invented values:** Use only invented names, keys, and addresses in examples, tests, and images. Use the domain `example.com`.

#### Tests

- **No change to the Mac of the developer:** The tests never use the real clipboard, the real Trash, the real settings, or the home folder.
- **Replacements:** The window tests use `Settings::temporary`, and replace the globals `Trash` and `SecretClipboard`.
- **Files:** Create files only in a folder of `tempfile`.
- **Servers:** The tests start their servers on `127.0.0.1`. No test contacts another computer.

#### Code

- **Files of the user:** Write a temporary file in the same folder, and then rename the file. A failure must leave the old content.
- **Removal of files:** Move a file to the Trash only through `kogu_files::removal`, which checks each file again before the move.
- **No `unsafe` code outside `kogu_macos`:** Describe in a `SAFETY` comment why each `unsafe` block is correct.
- **Commands:** Add a new command to `actions.rs` and to `ui/commands.rs`. The search and the list of the keys read the second file.

## Components and dependencies

- **Components:** Build the window with the components of [GPUI Kit](https://gpui-kit.com). Create an own element only if GPUI Kit has no component with the function, and describe the reason in a comment.
- **Versions:** Keep each crate at its latest version. The command `cargo update --dry-run --verbose` lists the crates with a newer version.
- **Older versions:** If another crate needs an older version, write the reason above the entry in `Cargo.toml`.
- **Unused crates:** Remove each crate and each feature that the code does not use.

## Sign the app with your own certificate

By default, `script/bundle` creates an ad hoc signature, so macOS cannot recognize two builds as the same app.
Each build can need the access to your folders again.

A certificate from your own keychain gives your builds the same identity on your own Mac:

1. Open **Keychain Access**, and select **Keychain Access** > **Certificate Assistant** > **Create a Certificate**.
2. Enter a name, such as `Kogu Development`.
3. Select the identity type **Self Signed Root**.
4. Select the certificate type **Code Signing**.
5. Run the script with the name of the certificate:

   ```sh
   CODESIGN_IDENTITY="Kogu Development" script/bundle
   ```

> [!CAUTION]
> Never add a certificate or its private key to the repository.

## Branches

| Branch | Content | Effect of each new commit |
| --- | --- | --- |
| `develop` | The latest state. `develop` is the default branch. | A workflow replaces the prerelease `nightly`. |
| `main` | The released state | A workflow publishes a release with a new tag. |

To submit a change:

1. Create a branch from `develop`.
2. Write the commit messages in the format of [Conventional Commits](https://www.conventionalcommits.org).
3. Open a pull request to `develop`.
4. After the check succeeds, merge the pull request with **Squash and merge** or **Rebase and merge**.

## Publish a release

1. Open a pull request from `develop` to `main`:

   ```sh
   gh pr create --base main --head develop --title "Release" --body ""
   ```

2. After the check succeeds, merge the pull request with **Create a merge commit**.

The release workflow then tests the commit, builds the app, and creates the tag and the release.

- **Format of the tag:** `vYYYY.MM.DD-N`, for example `v2026.12.28-1`
- **Date:** The date in Japan at the start of the workflow
- **Number:** `N` counts the releases of the date and starts at 1.

| Situation | Action |
| --- | --- |
| You want to build the same commit again. | Run `gh workflow run release.yml --ref main`. The release gets the next number. |
| You want to update the cask before the daily update of the [Homebrew tap](https://github.com/seijikohara/homebrew-tap). | Run `gh workflow run update.yml --repo seijikohara/homebrew-tap`. |
| The release workflow fails. | Correct the cause, and run the workflow again. A failed workflow publishes no release. |
| The nightly workflow fails. | Correct the cause, and run the workflow again. The previous nightly build stays available. |

## Protected branches and tags

[Rulesets](https://github.com/seijikohara/kogu/rules) protect the branches and the release tags.

- **Administrators:** The rules apply to everyone, including administrators.
- **Exception:** One GitHub App has an exception for `main` and for the tags.

| Ruleset | Target | Rules |
| --- | --- | --- |
| `develop` | `develop` | No deletion and no force push. A change needs a pull request, a successful check, and a linear history. |
| `Protect main branch` | `main` | No deletion and no force push. A change needs a pull request, a successful check, and a merge commit. |
| `Protect version tags` | `v*` | Nobody can move or delete a tag. |

The tag `nightly` has no protection, because each nightly build moves the tag.

## Write the documents

The [document standard](https://github.com/seijikohara/homebrew-tap/blob/main/docs/document-standard.md) applies to all apps of the Homebrew tap.
The most important rules:

- **Sentences:** Write one fact in each sentence, in the active voice, with at most 25 words.
- **Nouns:** Repeat the noun instead of a demonstrative such as `this` or `those`.
- **Facts:** State measured values and conditions. Do not state an opinion or a guess.
- **Form:** Prefer a list or a table to a long explanation.
- **README:** Describe what the app does for its user. Technical elements belong in `CONTRIBUTING.md`.
