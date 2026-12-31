<div align="center">

<img src="docs/images/icon.png" alt="Icon of Kogu" width="112">

# Kogu

**Kogu recognizes a value that you paste, and passes each result to the next tool**

[![CI](https://github.com/seijikohara/kogu/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/seijikohara/kogu/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/seijikohara/kogu?label=release)](https://github.com/seijikohara/kogu/releases/latest)
[![License](https://img.shields.io/github/license/seijikohara/kogu)](LICENSE)

[Install](#install) | [First steps](#first-steps) | [Tools](#tools) | [Privacy](#privacy) | [Performance](#performance) | [Limits](#limits) | [User guide](docs/guide.md) | [Contribute](CONTRIBUTING.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/start-dark.png">
  <img src="docs/images/start-light.png" alt="The start page with a pasted URL. A list below the URL shows the tools for the value, and each tool describes what the value is.">
</picture>

</div>

Kogu is an app with developer tools for Macs with Apple silicon.
The name is the Japanese word 工具 (*kōgu*), which means "tool".

- **Tools for a value:** Paste a text or an image, or drop a file. Kogu lists the tools that know the value, and describes the value, such as "JSON Web Token, expired 3 days ago".
- **Next tool:** The button **Use in…** passes a result to another tool. A folding ruler at the bottom of the window shows the way of the value, and returns you to each earlier tool with its values.
- **Results during the input:** A tool that only calculates shows the result after each change. A tool that contacts a server, or that needs a long time, waits for a click.
- **Search:** Press <kbd>⌘K</kbd> to find a tool or a command by its name. The search also recognizes a value that you type.
- **Values from other apps:** The service **Open in Kogu** sends a selected text or a selected file from another app to Kogu.
- **Hidden secrets:** Kogu hides created passwords and private keys until you show the value.
- **Network access only after a click:** Five tools use the network, and each of the tools waits for your click. Kogu contains no account, no telemetry, and no search for updates.

## Install

| Requirement | Value |
| --- | --- |
| Mac | Apple silicon. Kogu does not support an Intel processor. |
| macOS | 14 or later. Development and tests use macOS 26, and earlier versions are untested. |

### Install with Homebrew

1. Run the command:

   ```sh
   brew install --cask seijikohara/tap/kogu
   ```

2. [Approve the app](#approve-the-app).

| Task | Command |
| --- | --- |
| Update the app | `brew upgrade --cask kogu` |
| Remove the app | `brew uninstall --cask kogu` |
| Remove the app, your settings, and the data of the earlier versions | `brew uninstall --zap --cask kogu` |
| Install the nightly build | `brew install --cask seijikohara/tap/kogu@nightly` |
| Update the nightly build | `brew upgrade --cask kogu@nightly` |

- **Release:** The cask contains a new release within one day.
- **Nightly build:** The build contains the latest commit of the `develop` branch. `brew upgrade` skips the build unless you name the cask, because the build has no version.
- **One cask:** You can install only one of the two casks at the same time.

### Install without Homebrew

1. Download a build:

   | Build | Content | Download |
   | --- | --- | --- |
   | Release | The latest release, from the `main` branch | [`Kogu-arm64.zip`](https://github.com/seijikohara/kogu/releases/latest/download/Kogu-arm64.zip) |
   | Nightly | The latest commit of the `develop` branch | [`Kogu-nightly-arm64.zip`](https://github.com/seijikohara/kogu/releases/download/nightly/Kogu-nightly-arm64.zip) |

2. Open the archive.
3. Move **Kogu** to the **Applications** folder.
4. [Approve the app](#approve-the-app).

> [!NOTE]
> Kogu does not update itself. To update the app, repeat the steps.

### Change from Kogu 0.0.6 or earlier

Kogu 0.0.6 and the earlier versions are another app with the same name.

1. If you set up the privileges of the Network Scanner, open **System Settings** > **General** > **Login Items & Extensions**, and turn off **Kogu**.
2. Quit the earlier Kogu, and move the app to the Trash. Homebrew does not replace an app that Homebrew did not install.
3. [Install Kogu](#install-with-homebrew).

| Part of the earlier version | Replacement |
| --- | --- |
| Network Scanner, Wi-Fi Analyzer, and Network Interfaces | [Vicinity](https://github.com/seijikohara/vicinity) |
| Settings, pins, and history | None. Kogu starts with its own settings. |
| Windows and Linux | None. [Kogu 0.0.6](https://github.com/seijikohara/kogu/releases/tag/v0.0.6) is the last version for both systems. |

### Approve the app

macOS blocks the first start of Kogu, because Apple has not notarized the app.

- **Reason:** The notarization needs a paid Apple Developer account, which the project does not have.
- **Repetition:** macOS asks again after each update, because macOS cannot recognize two builds as the same app.

> [!IMPORTANT]
> Approve the app only if you trust the repository.

1. Open **Kogu**. macOS shows a warning.
2. In the warning, select **Done**, not **Move to Trash**.
3. Open **System Settings** > **Privacy & Security**.
4. Under **Security**, select **Open Anyway** next to the message about Kogu. The button disappears about one hour after step 1.
5. Enter your login password.

Apple describes the steps in [Safely open apps on your Mac](https://support.apple.com/en-us/102445).

### Verify the download

GitHub signs a record of the origin of each build.
Before you open the archive, run the command to make sure that the repository produced your download:

```sh
gh attestation verify Kogu-arm64.zip --repo seijikohara/kogu
```

- **Nightly build:** Use the name of the nightly archive, `Kogu-nightly-arm64.zip`.
- **Error:** If the command reports an error, delete the archive, and download the archive again.

## First steps

| Goal | Action |
| --- | --- |
| Find the tools for a value | Press <kbd>⌘N</kbd>, and paste the value. |
| Open a tool from the list | Select the tool with <kbd>↑</kbd> and <kbd>↓</kbd>, and press <kbd>⏎</kbd>. |
| Start with the content of the clipboard | Press <kbd>⇧⌘V</kbd>. |
| Start with a file | Drop the file on the start page. |
| Start with a text in another app | Select the text, and open the menu of the app. Select **Services** > **Open in Kogu**. |
| Find a tool by its name | Press <kbd>⌘K</kbd>. |
| See what a tool does | Open the tool, and press <kbd>⌥⌘E</kbd> to load an example. |
| Copy the first value of a result | Press <kbd>⇧⌘C</kbd>. |
| Pass a result to another tool | Click **Use in…** next to the result, and select the tool. |
| Return to an earlier tool | Click the name of the tool in the folding ruler. |
| Add a tool to the favorites | Press <kbd>⌘D</kbd>. |

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/trail-dark.png">
  <img src="docs/images/trail-light.png" alt="The tool Table with three places. The folding ruler at the bottom shows that the value came from Base64 through Structured Data to Table.">
</picture>

The [user guide](docs/guide.md) explains all tools, all settings, and all keyboard shortcuts.

## Tools

| Group | Tools | Use |
| --- | --- | --- |
| [Data](docs/guide.md#data) | Structured Data, SQL, Table, Test Data | Format, query, compare, and convert JSON, YAML, XML, TOML, CSV, and SQL. Create rows of invented data. |
| [Encode](docs/guide.md#encode) | Base64, URL, Escape, Compress, Text Encoding | Encode and decode a text or a file, and read a text in another character encoding. |
| [Text](docs/guide.md#text) | Compare Texts, Regular Expression, Letter Case, Lists, Characters, Markdown, Placeholder Text | Compare, search, change, and create texts. Find invisible characters. |
| [Security](docs/guide.md#security) | JSON Web Token, Certificate, Hash, Password Hash, Password, RSA, SSH Key, OpenPGP Key | Read and check tokens, certificates, and checksums. Create passwords and keys. |
| [Numbers and time](docs/guide.md#numbers-and-time) | Date and Time, Cron, Number Base, Version, UUID | Convert and compare dates, numbers, and versions. Explain cron expressions, and create identifiers. |
| [Network](docs/guide.md#network) | HTTP Request, WebSocket, Webhook Receiver, DNS, TLS Certificate, Subnet, IP Address, MAC Address, HTTP Status, MIME Type | Send and receive requests, and check servers. Calculate networks, and look up addresses and codes. |
| [Files](docs/guide.md#files) | File Inspector, Hex Editor, Archive, Folder Sizes, Duplicate Files, File Watch, Disks, Path, Image, QR Code | Look into files, archives, and folders. Convert images, and create or read QR codes. |

<table>
  <tr>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/json-dark.png">
        <img src="docs/images/json-light.png" alt="The tool Structured Data with an order in one line of JSON, and the formatted order as the result">
      </picture>
    </td>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/compare-dark.png">
        <img src="docs/images/compare-light.png" alt="The tool Compare Texts with two versions of a settings file, and the differences as the result">
      </picture>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/table-dark.png">
        <img src="docs/images/table-light.png" alt="The tool Table with four invented people in CSV, and the same people in a table as the result">
      </picture>
    </td>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/token-dark.png">
        <img src="docs/images/token-light.png" alt="The tool JSON Web Token with an invented token and its secret. The result shows the content of the token and the check of the signature.">
      </picture>
    </td>
  </tr>
</table>

## Privacy

Kogu recognizes a value on your Mac, without a network connection. Only five tools use the network:

| Tool | Connection | Start |
| --- | --- | --- |
| HTTP Request | The server of the URL, and the servers of its redirects | **Send** |
| WebSocket | The server of the URL, until you click **Disconnect** | **Connect** |
| Webhook Receiver | None to a server. Other programs contact Kogu until you click **Stop**. | **Start** |
| DNS | The selected name server | **Look up** |
| TLS Certificate | The server that you enter. Kogu sends no request. | **Check** |

- **Names of servers:** macOS looks up the address of a server with your name server.
- **Certificates:** macOS checks the certificate of a server, and can contact the authority of the certificate.
- **Links:** A link opens your browser.
- **Values and results:** Kogu keeps the values and the results in the memory until you quit the app. The settings contain no value and no result.
- **Settings:** The settings stay on your Mac. The settings contain the appearance, the text size, the state of the sidebar and of the long lines, the favorites, and the recent tools.

Kogu treats a secret, such as a created password or a private key, differently from other results:

- **Display:** Kogu shows the secret only after you click the eye next to the secret.
- **Clipboard:** A copied secret has a mark, so a clipboard manager that knows the mark does not save the secret.
- **Files:** Kogu saves a secret with permissions that let only your user account read the file.
- **Next tool:** The next tool shows a secret that you pass with **Use in…**. Kogu warns you before you select the tool.

> [!WARNING]
> A server that you contact receives the values that you enter in the tool. Check the address before you send a password or a token.

## Performance

| State | Measurement | Value |
| --- | --- | --- |
| Open window | Memory | 30 MB |
| Open window without use | CPU time in 10 min | 0.19 s |
| On the disk | Size of the app | 71 MB |

<details>
<summary>Conditions of the measurement</summary>

- **Build:** A release build on December 31, 2026
- **Mac:** Apple M2 Pro with 32 GB of memory and macOS 26.7.5
- **Memory:** The physical footprint that the command `footprint` reports
- **Open window:** The start page was open, and the display slept during the measurement.

</details>

## Limits

### Values and results

- **One window:** Kogu has one window, and each tool keeps one set of values.
- **Large files in a text field:** A field for a text loads a file of at most 10 MB, because the editor shows a longer text too slowly. Many tools read a larger file directly, and the guide lists the limit of each tool.
- **Long lines:** If the long lines of a result have more than 1 MB together, Kogu shows only the first 1 MB of the result. **Copy** and **Save…** use the complete result.
- **Search in a field:** A field with a line of more than 50,000 characters has no search, because the window would react too slowly.
- **Colors:** A text of more than 1 MB has no colors, because the colors use much memory.
- **Replaced files:** If you replace a file with a saved result, your user account owns the new file. The other hard links of the old file keep the old content.

### Data and security tools

- **JSON:** Structured Data accepts comments and trailing commas, but no other extension of JSON5. For JSON Lines, use Table.
- **JSONPath:** Kogu cannot interrupt a JSONPath query, because the library offers no way to stop. A query with several descents, such as `$..*..*..*`, can continue in the background after a click on **Stop**.
- **Password hashes:** A bcrypt, scrypt, or Argon2 calculation continues in the background after a click on **Stop**, because the libraries offer no way to stop. The limits of the settings keep the time below 30 seconds on an Apple M2 Pro.
- **Certificates:** The check of a chain does not compare the length of the chain with the path length in the certificates.
- **RSA:** The encryption supports OAEP only with SHA-1 and SHA-256.
- **UUID:** Kogu cannot create a UUID of version 3.

### Network tools

- **Direct connections:** Kogu contacts a server directly, and does not use a proxy.
- **HTTP Request:** The tool sends no multipart form, stores no cookies, and keeps no history of the requests.
- **Devices and Wi-Fi:** Kogu does not search for devices, measure Wi-Fi networks, or list network interfaces. [Vicinity](https://github.com/seijikohara/vicinity) from the same author performs the three tasks.

### File tools

- **Archives:** Kogu shows the content of an archive, but does not unpack the archive. [Valise](https://github.com/seijikohara/valise) from the same author unpacks archives.
- **Images:** A conversion creates one format at a time. Kogu refuses an animation with more than 100,000,000 pixels in all its images, because all images are in the memory at once.
- **Metadata of images:** If you turn off **Remove metadata**, the private data of the camera maker can stay in the file. The data can contain a small preview of the original image.
- **QR codes:** The tool creates codes for a text, a URL, a Wi-Fi network, a contact, an e-mail, and a phone number. The tool offers colors, but no logo and no other shapes.
- **Duplicate files:** Kogu compares the files again before the move to the Trash. If another program changes a file directly after the comparison, Kogu does not always find the change.

### Scope

- **Markdown:** The preview shows no images, and shows HTML as text, because the text can come from an unknown source.
- **Language:** The app is available only in English.

## Prior art

| Project | Idea |
| --- | --- |
| [CyberChef](https://github.com/gchq/CyberChef) | A recipe with several operations for one input, and the automatic detection of an encoding |
| [DevToys](https://devtoys.app) | One app with the small tools of a developer, which finds the best tool for the content of the clipboard |

Kogu is an independent project and contains no code from the listed projects.

## License

- **Kogu:** [MIT license](LICENSE)
- **Dependencies:** The app contains the licenses in `Contents/Resources/ThirdPartyLicenses.txt`.
- **Names of the manufacturers:** The names come from the public registries of the [IEEE Registration Authority](https://standards.ieee.org/products-programs/regauth/). The app contains a shortened copy, so Kogu does not contact the IEEE.
