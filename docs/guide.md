# Use Kogu

The guide is for developers who installed Kogu. For the installation, read the [README](../README.md#install).

- [Know the window](#know-the-window)
- [Start from a value](#start-from-a-value)
- [Find a tool](#find-a-tool)
- [Use the result](#use-the-result)
- Tools: [Data](#data), [Encode](#encode), [Text](#text), [Security](#security), [Numbers and time](#numbers-and-time), [Network](#network), [Files](#files)
- [Change files safely](#change-files-safely)
- [Control the use of the network](#control-the-use-of-the-network)
- [Change the settings](#change-the-settings)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Solve a problem](#solve-a-problem)
- [What Kogu stores](#what-kogu-stores)

## Know the window

Kogu has one window with four parts.

| Part | Content |
| --- | --- |
| Title bar | The button **New value**, the name of the tool, its modes, and the commands of the tool |
| Sidebar | The search, your favorites, and the tools in seven groups |
| Page | The start page, or the fields and the result of a tool |
| Trail | The connected tools on a folding ruler, at the bottom of the window |

- **Border:** Drag the border between the fields and the result to change their sizes. In a narrow window, the result is below the fields.
- **Sidebar:** Press <kbd>⌘\\</kbd> to show or hide the sidebar. Select the title of a group to close or open the group.
- **Active tools:** A dot in the sidebar shows each tool with an open connection or a running watch. A ring shows each tool that still works on its result.
- **State:** Each tool keeps its values and its result until you quit Kogu.
- **Language:** The user interface is in English.

## Start from a value

Paste a value on the start page, and Kogu shows the tools that recognize the value.

1. Press <kbd>⌘N</kbd> to open the start page.
2. Press <kbd>⌘V</kbd> to paste the value.
3. Press <kbd>↑</kbd> or <kbd>↓</kbd> to select a tool under **Tools for the value**. The first tool is the most certain one.
4. Press <kbd>⏎</kbd>. The tool opens with the value, and shows the result.

> [!TIP]
> In another app, copy a value. Then press <kbd>⇧⌘V</kbd> in Kogu to open the start page with the content of the clipboard.

| Source of the value | Action |
| --- | --- |
| Text | Type or paste the text. <kbd>⇧⏎</kbd> adds a line. |
| Clipboard | Select **Fill from the clipboard**. Kogu accepts a text, an image, and copied files. |
| Files and folders | Drop the files on the window or on the icon of Kogu, or select **Open With** in the Finder. |
| Selection in another app | Select **Services** > **Open in Kogu** in the menu of the app. |

- **No match:** If no tool recognizes a text, select **Choose a tool…**, and select a tool for the text. A file or an image opens only in the tools that recognize it.
- **Files in iCloud:** If the content of a file is not on your Mac, Kogu recognizes the file only by its name. macOS downloads the content when a tool opens the file.
- **Empty page:** Without a value, the start page shows your favorites, the recent tools, and three examples.

## Find a tool

Press <kbd>⌘K</kbd> to search the tools and the commands.

- **Name or topic:** Type a name such as `Table`, or a topic such as `jwt`.
- **Command:** Type the name of a command, such as `Larger text`.
- **Value:** Type or paste a value. The group **Open as** contains the tools that recognize the value.

Press <kbd>⌘D</kbd> to add the open tool to **Favorites** in the sidebar. The same keys remove a favorite.

### Learn a tool with an example

Press <kbd>⌥⌘E</kbd> to fill the fields with an example. A tool or a mode that needs a file has no example.

### Run a tool

| Kind of tool | Start |
| --- | --- |
| Calculation | The tool runs after each change of a field. |
| New values, such as a password | The tool runs after each change, and the button creates other values. |
| Long work, or use of the network | The tool runs after a click on its button, such as **Send**. |
| Connection or watch | The tool runs from **Connect** or **Start** until **Disconnect** or **Stop**. |

- **Keys:** <kbd>⌘⏎</kbd> runs a tool, and <kbd>⌘.</kbd> stops a tool. A tool runs only once while you hold the keys.
- **Changed fields:** If you change a field after a click, the result becomes faint. A message tells you that the result belongs to earlier values, and its button runs the tool again.
- **Files as input:** Drop a file on a field, or select **Open…**. A field that shows the text of the file accepts files up to 10 MB, and colors the text up to 1 MB.

## Use the result

Each part of a result has its own buttons.

| Task | Action |
| --- | --- |
| Copy a part | Select the copy button of the part. |
| Copy the first value of the result | Press <kbd>⇧⌘C</kbd>. |
| Save a part | Select **Save…**. The panel starts in the Downloads folder. |
| Open a part in the next tool | Select **Use in…**. |
| Read a large part | Select **Expand**. |
| Find a text | Press <kbd>⌘F</kbd>. |

### Pass a result to the next tool

**Use in…** connects two tools. For example, you can decode a Base64 text, and format the JSON in the result.

1. Select **Use in…** at a part of the result.
2. Select a tool under **Tools for the value** or **Other tools**. The tool opens with the value.
3. To go back, select a step in the trail at the bottom of the window.

- **Trail:** The trail contains the last eight steps with their values.
- **Other direction:** If you select **Use in…** at an earlier step, the trail removes the later steps.

### Work with a table

- **Sort:** Select the title of a column to sort the rows. The third click restores the original order.
- **Filter:** Type in the filter above the rows. For a table with less than 20 rows, press <kbd>⌘F</kbd> to open the filter.
- **Copy:** The copy button writes text with tabs between the columns. The menu contains **Copy as CSV** and **Copy as Markdown**.
- **Copy rows:** Select rows, and press <kbd>⌘C</kbd> to copy the rows without the titles.
- **Save:** **Save…** writes a CSV file with the visible rows.

### Save a result

- **Existing file:** Kogu writes a temporary file, and then replaces the existing file. If the save fails, the existing file keeps its content.
- **Kept information:** The new file keeps the permissions, the group, the creation date, the Finder tags, and the access control list of the file that it replaces.
- **Lost information:** Your user account owns the new file. The other hard links of the old file keep the old content.
- **Folder:** The save fails if you have no write permission for the folder.

### Handle secret values

Kogu marks passwords, private keys, and JSON Web Tokens as secret when a tool creates the value. Kogu also marks a password that a tool finds in a URL or in a QR code.

- **Window:** Kogu hides a secret value until you select **Show**.
- **Clipboard:** Kogu marks a copied secret as concealed. A clipboard manager that respects the mark does not store the secret.
- **File:** Only your user account can read and write a saved secret, because its file has the permissions `0600`. Kogu does not copy the access control list of an earlier file.
- **Your input:** A text field shows a pasted secret, such as a private key. Only the fields for passwords, passphrases, tokens, API keys, and HMAC keys hide the text.
- **Next tool:** **Use in…** can open a secret in a tool that shows its text. A note tells you before you select the tool.

> [!WARNING]
> Other apps can read the clipboard. Copy another text after you paste a secret.

## Data

### Structured Data

The tool works with JSON, YAML, XML, and TOML. The tool detects the format of the content.

| Mode | Result |
| --- | --- |
| **Format** | The content with an indent of two spaces, four spaces, or a tab, or on the smallest number of lines |
| **Query** | The matches of a query, such as `$.items[?@.price > 10].name` |
| **Compare** | A table with the location, the left value, the right value, and the change |
| **Convert** | The content in one of the other formats |
| **Schema** | A JSON Schema for the content, or the violations of a schema |
| **Types** | Types for TypeScript, Rust, Go, Java, Kotlin, C#, Swift, Python, or PHP |

| Content | Query language | Example |
| --- | --- | --- |
| JSON, YAML, TOML | JSONPath | `$.items[?@.price > 10].name` |
| JSON, YAML, TOML | jq | `.items[] \| select(.price > 10) \| .name` |
| XML | XPath 1.0 | `//item[1]/name` |

- **JSON input:** The tool accepts comments and trailing commas, and writes JSON without them. The tool does not read JSON5, and the tool [Table](#table) reads JSON Lines.
- **Numbers:** **Format** keeps all digits of a number.
- **Convert:** A caution names the parts that the new format cannot contain, such as comments.
- **jq:** A filter can use only the content. Functions that read other data or end the program, such as `env` and `halt`, are not available.
- **Schema:** Kogu does not load a schema from another file or address.
- **Long queries:** A JSONPath query with several `..` parts, such as `$..*..*..*`, needs a long time for a large content.

| Limit | Value |
| --- | --- |
| Content, and result | 20 MB each |
| Depth | 256 levels |
| Calculation of a jq filter | 10 seconds |
| Rows with matches, and differences | 100,000 each |
| Violations of a schema | 10,000 |

### SQL

The tool formats SQL statements for a selected dialect. If the tool cannot keep the meaning of the text, the text stays the same.

| Field | Choices |
| --- | --- |
| Dialect | Standard, PostgreSQL, MySQL, SQLite, SQL Server |
| Keywords | Uppercase, lowercase, or unchanged |
| Style | Two spaces, four spaces, or compact |

- **Limit:** The source and the result can have up to 20 MB each.

### Table

The tool shows a table, and converts the table to another format. The result includes the type, the smallest value, and the largest value of each column.

| Direction | Formats |
| --- | --- |
| Input | CSV, TSV, columns with semicolons or pipes, JSON, JSON Lines |
| Output | JSON, JSON Lines, YAML, CSV, TSV, Markdown, HTML, SQL |

- **Columns:** Type names in **Columns** to select, sort, and rename the columns. For example, `name, email=mail` keeps two columns, and renames `email` to `mail`.
- **Formulas:** A caution names values that a spreadsheet app reads as a formula. Kogu does not change the values.
- **Long numbers:** A column with numbers of more than 15 digits stays text, because many JSON readers round long numbers.
- **Excel:** The tool does not read workbooks. Save the sheet as CSV first.

| Limit | Value |
| --- | --- |
| Input file | 50 MB |
| Columns | 1,000 |
| Values | 5,000,000 |
| Rows in the window | 100,000 |
| Converted text | 20 MB |

### Test Data

The tool creates rows of invented data. Each column has a name and a type.

| Type | Values |
| --- | --- |
| `name` | Names of people in the selected language |
| `integer 1..100` | Whole numbers in the range |
| `choice red\|green\|blue` | One of the words |
| `date 2026-01-01..2026-12-31` | Dates in the range |
| `pattern [A-Z]{3}-\d{4}` | Texts that match the pattern |

- **More types:** The field for the type suggests all types.
- **Language:** The languages are English, Japanese, French, German, and Spanish.
- **Seed:** The same text in **Seed** creates the same rows. An empty field creates other rows after each click on **Generate**.
- **Limit:** A table can have up to 100,000 rows and 50 columns. The window shows the first 200 rows, and the text contains all rows.

## Encode

The tools accept up to 100 MB of input, and show a text of up to 20 MB. For binary data, the window shows the first 65,536 bytes, and a saved file contains all bytes.

### Base64

The tool encodes a text or a file, and decodes a text. **Decode** detects the encoding, and shows an image if the data contains one.

| Input in **Decode** | Result |
| --- | --- |
| `QSB0b29sYm94IGZvciBkZXZlbG9wZXJzIPCfp7A=` | `A toolbox for developers 🧰` |

- **Encodings:** The encodings are Base64, Base64 for URLs, Base32, Base58, Ascii85, and hexadecimal.
- **Data URL:** **Encode** can write a data URL for HTML and CSS.
- **Limit:** Base58 accepts up to 32,768 bytes, because its calculation needs a long time for more data.

### URL

| Mode | Result |
| --- | --- |
| **Read** | The parts of a URL, and a table of the parameters in the query |
| **Encode** | A text for a query, a path, or a form, or a complete URL |
| **Decode** | The text without percent-encoding |

- **Tracking:** **Read** marks the parameters that track people, such as `utm_source`, and shows the URL without them.
- **Warnings:** **Read** warns about a host with letters that look like other letters, and about a user name that looks like a host.
- **Several URLs:** Type one URL in each line to get a table with up to 100,000 rows.

### Escape

The tool escapes a text for a format, and restores the original text.

| Input in **Unescape** for JSON | Result |
| --- | --- |
| `"Kogu says \"hello\"."` | `Kogu says "hello".` |

- **Formats:** The formats are JSON, JavaScript, HTML, XML, CSV, Shell, PowerShell, SQL, Regular expression, Java, and C.

### Compress

The tool compresses a text or a file, and expands compressed data.

| Mode | Behavior |
| --- | --- |
| **Compress** | Writes gzip, zlib, Deflate, Brotli, or Zstandard with one of three levels |
| **Expand** | Detects the method, and shows the original data |

- **Limit:** The expanded data can have up to 200 MB.
- **Zstandard:** The tool does not expand data that needs a dictionary or a long window.
- **Files with several entries:** Use the tool [Archive](#archive) for a ZIP, 7z, or tar file.

### Text Encoding

| Mode | Result |
| --- | --- |
| **Read** | The text of bytes in an encoding such as Shift_JIS or UTF-16 |
| **Write** | The bytes of a text in the selected encoding |

- **Input for Read:** The tool accepts a file, hexadecimal digits, or Base64. For example, `93 8c 8b 9e` is the Shift_JIS form of 東京.
- **Damaged text:** In **Read**, paste a text that another app decoded with the wrong encoding, up to 1 MB. The tool shows texts that can be the original.
- **Lost characters:** **Write** lists the characters that the selected encoding cannot contain, up to 1,000 places.

## Text

The tools accept texts and files up to 20 MB, and show up to 100,000 rows in a table.

### Compare Texts

The tool shows the different lines and words of two texts, and creates a patch.

- **Options:** You can ignore spaces, the case of letters, and blank lines.
- **Large differences:** If the comparison needs more than 0.7 seconds, the tool compares larger blocks. A note tells you about the change.
- **Invisible differences:** A note tells you about different line ends and byte order marks.

### Regular Expression

The tool tests a pattern against a text, and shows the matches, the groups, and an explanation. You can type the pattern as `\d+` or `/\d+/i`.

| Engine | Properties |
| --- | --- |
| Backtracking | Supports back references and look-around. Accepts a text up to 2 MB. |
| Linear time | Has no back references and no look-around. The search time grows only with the length of the text. Accepts a text up to 20 MB. |

- **Replacement:** Use `$1`, `${name}`, `$<name>`, or `\1` for a group.
- **Slow patterns:** A caution names a part of the pattern that can need a long time.
- **Limits:** The search stops after 0.8 seconds. The tool shows up to 10,000 matches, and writes up to 100 MB of replaced text.

### Letter Case

The tool writes a name in forms such as `camelCase`, `snake_case`, and `kebab-case`. The tool also converts between half width and full width, and between Hiragana and Katakana.

- **Several lines:** The tool converts each line. Select one form to get a text with all lines.

### Lists

| Mode | Result |
| --- | --- |
| **Compare** | The entries in both lists, and the entries in only one list |
| **Clean** | The list in another order, without duplicates, or with the number of equal lines |
| **Join and split** | Lines as one text with a separator, or a text as lines |

### Characters

The tool lists the characters of a text with their code points and names, up to 2,000 characters. The tool finds invisible characters, and letters that look like other letters.

- **Repair:** Select **Remove invisible characters**, or select a Unicode form such as **NFC**, to get a corrected text.

### Markdown

| Result | Content |
| --- | --- |
| **Preview** | The page as GitHub Flavored Markdown, up to 1 MB |
| **HTML** | The HTML without scripts and other unsafe parts |
| **Plain text** | The text without marks |
| **Table of contents** | A list with links to the headings |

- **Images:** The preview shows the alternative text of an image, because Kogu loads nothing from the network for the preview.
- **Links:** The preview opens only web and e-mail addresses.

### Placeholder Text

The tool creates Latin, English, or Japanese text for a draft layout. Select the unit, and an amount from 1 to 200.

## Security

The tools of the group calculate on your Mac, and use no network.

### JSON Web Token

| Mode | Result |
| --- | --- |
| **Read** | The header, the claims, the times, and the state of the signature |
| **Create** | A signed token for your claims |

- **Signature:** **Read** checks the signature after you enter the secret, the public key, the certificate, or the JWK. Without a key, the content of a token is not proof of its origin.
- **Expiration:** **Create** can add an expiration in 1 hour, 1 day, or 30 days.
- **Limit:** A token can have up to 10 MB.

### Certificate

The tool reads X.509 certificates, certificate requests, and revocation lists as PEM, DER, or Base64. For several certificates, the tool checks the order and the signatures of the chain.

- **Trust:** The tool does not check whether macOS trusts the root certificate, or how many authorities a certificate permits below itself. For the trust in the certificate of a server, use the tool [TLS Certificate](#tls-certificate).
- **Other containers:** The tool does not read PKCS #7 and PKCS #12 files.

| Limit | Value |
| --- | --- |
| Input | 100 MB |
| Certificates with all details | 20 |
| Rows of a revocation list | 10,000 |

### Hash

| Mode | Result |
| --- | --- |
| **One value** | The hashes of a text or a file with all methods |
| **Files** | The hashes of up to 100,000 files with one method |

- **Methods:** The methods are MD5, SHA-1, SHA-256, SHA-384, SHA-512, SHA3-256, SHA3-512, BLAKE3, and CRC32.
- **Check one value:** Paste a hash into **Expected hash**. The tool finds the method that has the same hash.
- **Check files:** Add a checksum file from a command such as `shasum` or `openssl`. The tool compares each file with its line.
- **HMAC:** Type a key in **HMAC key** to get the HMAC values.

### Password Hash

The tool creates a hash for the storage of a password, and checks a password against a stored hash.

| Method | Default for a new hash |
| --- | --- |
| Argon2id | 19 MiB of memory, 2 passes, parallelism 1 |
| bcrypt | Cost 12 |
| scrypt | Cost 2^17 |
| PBKDF2-SHA256 | 600,000 iterations |

- **Weak settings:** A caution appears if the settings are below the recommendation of OWASP.
- **bcrypt:** The method uses only the first 72 bytes of a password.
- **Stop:** **Stop** closes the task on the screen. The calculation of bcrypt, scrypt, or Argon2 continues to its end in the background, because Kogu cannot interrupt the methods.
- **Limits:** **Check** accepts hashes with up to 1 GiB of memory, and with a bcrypt cost up to 18.

### Password

| Mode | Result |
| --- | --- |
| **Create** | Passwords from characters, words, or digits |
| **Check** | The strength of a password, and the reasons for a low strength |

- **Defaults:** A new password has 20 characters. A passphrase has 7 words, and a PIN has 6 digits.
- **Privacy:** **Check** calculates on your Mac, and sends the password to no server.
- **Limit:** **Check** uses only the first 64 characters of a password.

### RSA

| Mode | Methods |
| --- | --- |
| **Create** | A pair of keys with 2048, 3072, or 4096 bits, as PKCS #8 or PKCS #1 |
| **Encrypt**, **Decrypt** | OAEP with SHA-256 or SHA-1, or PKCS #1 v1.5 |
| **Sign**, **Verify** | PSS or PKCS #1 v1.5, with SHA-256, SHA-384, or SHA-512 |

- **Length:** RSA encrypts only a short text. The size of the key and the method set the limit.
- **Passphrase:** A passphrase protects a new PKCS #8 key.

### SSH Key

| Mode | Result |
| --- | --- |
| **Create** | A pair of keys with Ed25519, RSA, or ECDSA |
| **Read** | The type, the size, the comment, and the fingerprints of keys |

- **Files:** Save the private key as `id_ed25519` and the public key as `id_ed25519.pub` in the folder `~/.ssh`.
- **Input for Read:** The tool reads public keys, private keys, `authorized_keys`, and `known_hosts`, up to 20 MB.

### OpenPGP Key

| Mode | Result |
| --- | --- |
| **Create** | A pair of keys for a name and an e-mail address |
| **Read** | The user IDs, the fingerprints, the dates, and the subkeys of a key |

- **Input for Read:** Paste the output of `gpg --armor --export`.
- **Scope:** The tool does not sign or encrypt messages.

> [!IMPORTANT]
> Kogu does not store the keys that you create. Save the private key before you quit Kogu.

## Numbers and time

### Date and Time

| Mode | Example of the input | Result |
| --- | --- | --- |
| **Convert** | `1798678800` | The time as Unix time, ISO 8601, and other formats |
| **Difference** | `2026-04-01 09:00` and `2026-12-31 18:30` | The time between both dates, and the number of weekdays |
| **Add** | `2026-12-31 10:00` and `2 weeks 3 days` | The new date |
| **Time zones** | `2026-12-31 10:00` | The time in other cities |

- **Words:** The tool also reads words such as `now` and `in 3 hours`.
- **Slashes:** The tool refuses a date such as `12/31/2026`, because the order of the day and the month is not certain.
- **Weekdays:** The number of weekdays includes holidays.

### Cron

The tool explains a cron expression, and shows the next 10 runs. For example, `*/15 9-17 * * MON-FRI` runs every 15 minutes from 9:00 to 17:45 on weekdays.

- **Formats:** The tool reads Unix, Quartz, and AWS expressions, and expressions with seconds.
- **Time zone:** The runs use the time zone of your Mac, unless you select another time zone.
- **Build:** The mode **Build** creates an expression from a schedule.

### Number Base

The tool converts a number between bases, and shows its bits. For example, `0x1F9F0` is 129520 in base 10.

- **Bases:** The tool shows the bases 2, 8, 10, 16, and 36.
- **Size:** Select a size from 8 to 128 bits, and then select **Signed** to read the bits as a signed number.
- **Limit:** A number can have up to 100,000 characters.

### Version

The tool reads, compares, and sorts semantic versions.

| Mode | Example of the input | Result |
| --- | --- | --- |
| **Read** | `1.2.3-rc.1+build.456` | The parts, and the next versions |
| **Compare** | `1.4.2` and `2.0.0-beta.1` | The higher version |
| **Range** | `^1.2.0` | The versions in a range of npm or Cargo |
| **Sort** | One version in each line | The versions in order |

### UUID

| Mode | Result |
| --- | --- |
| **Create** | UUID version 7, 4, 1, or 5, ULID, or Nano ID |
| **Read** | The version, the time, and the other parts of each value |

- **Version 5:** The tool creates one value from a namespace and a name. The same input gives the same value.
- **Limit:** The other kinds give up to 1,000 values at once.

## Network

Five tools of the group use the network, and only after a click. For the details, read [Control the use of the network](#control-the-use-of-the-network).

### HTTP Request

| Mode | Result |
| --- | --- |
| **Request** | The status, the headers, the body, the times, and the redirects of an answer |
| **Code** | The request as cURL, HTTPie, JavaScript, Python, Go, or Rust, without a connection |

- **cURL:** Paste a `curl` command on the start page to fill the fields. **Not in the request** lists the parts that Kogu cannot send.
- **Secrets in code:** The code reads a token or a password from an environment variable, and does not contain the value.
- **Redirects:** Kogu follows up to 10 redirects. Kogu does not send secret headers to another server.
- **Not available:** The tool does not support proxies, multipart forms, and stored cookies.

| Limit | Value |
| --- | --- |
| Body of the request | 100 MB |
| Answer | 50 MB |
| Timeout | 30 seconds by default, up to 600 seconds |

### WebSocket

The tool connects to a server such as `wss://live.example.com/orders`, and shows the messages in both directions.

1. Type the URL, and select **Connect**.
2. Type a message, and press <kbd>⌘⏎</kbd> to send the message.
3. Select **Disconnect** to close the connection.

- **Limits:** A message can have up to 10 MB. The connection ends after 10,000 events or 200 MB of received data.

### Webhook Receiver

The tool starts a server on your Mac, and shows the requests that other programs send to the server.

1. Select the port. The port `0` selects a free port.
2. Select **Start**, and copy the URL from the page.
3. Send a request to the URL from another program.
4. Select **Stop** to close the server.

- **Answer:** Set the status, the content type, and the body of the answer before the start.
- **Limits:** A body can have up to 10 MB. The server stops after 1,000 requests or 200 MB.

### DNS

The tool looks up the DNS records of a domain such as `example.com`. For an IP address, the tool looks up the name.

- **Types:** Select one record type, or **All common types**.
- **Server:** Select the name server of your Mac, Cloudflare, Google, Quad9, or the address of another server.
- **Limit:** A lookup stops after 10 seconds.

### TLS Certificate

The tool shows the certificate chain of a server such as `example.com:8443`, the TLS version, and whether macOS trusts the certificate.

- **Host name:** Type a name in **Host name** to check the certificate for a name that differs from the address of the server.
- **Limit:** The connection stops after 30 seconds.

### Subnet

| Mode | Example of the input | Result |
| --- | --- | --- |
| **Read** | `192.0.2.10/26` | The range, the mask, and the purpose of the network |
| **Split** | `192.0.2.0/24` with the new prefix 26 | The smaller networks, up to 65,536 in the window |
| **Merge** | One network or range in each line | The smallest list of networks |
| **Contains** | A list of networks, and a list of addresses | The network that contains each address |

### IP Address

The tool shows the forms, the purpose, and the reverse name of an IPv4 or IPv6 address. A caution appears if programs read the address in different ways, such as `010.0.0.1`.

### MAC Address

The tool finds the manufacturer of an address such as `00:00:5e:00:53:01`, and writes the address in other forms. Paste one address in each line to get a table.

- **Private address:** A random address shows no manufacturer, because the device or its system created the address.

### HTTP Status

The tool explains a status code such as `429` with its causes and its corrections. Type `5xx` or a word such as `timeout` to search the codes.

### MIME Type

The tool finds the type for a file extension, and the extensions for a type. The tool also explains a header such as `Content-Type: text/html; charset=utf-8`.

## Files

Except for the Hex Editor and the Trash of [Duplicate Files](#duplicate-files), the tools do not change your files.

### File Inspector

The tool finds the type of a file from its content, and shows the size, the dates, the permissions, and the attributes. A caution appears if the extension does not match the content.

- **Bytes:** The tool shows the first 1,024 bytes, and up to 2,000 texts from the first 64 MB.

### Hex Editor

The editor shows and changes the bytes of a file.

1. Select a file.
2. Select **Overwrite** to change bytes, or **Insert** to add and remove bytes.
3. Type hexadecimal digits, or press <kbd>⇥</kbd> to type characters.
4. Press <kbd>⌘S</kbd> to save the file.

- **Values:** Select **Little endian** or **Big endian** to read the bytes at the position as numbers.
- **Position:** Press <kbd>⌘L</kbd> to go to a position such as `1024` or `0x400`.
- **Next tool:** **Use text in…** and **Use hex in…** open the selected bytes in another tool.

| Limit | Value |
| --- | --- |
| File | 1 GB |
| Inserted bytes | 256 MB |
| Copied bytes | 16 MB |
| Undo | 10,000 steps |

### Archive

The tool lists the content of an archive without unpacking a file. The tool reads ZIP, 7z, and tar archives, and files that use the ZIP format, such as `jar` and `apk`.

- **Warnings:** The tool warns about paths and links that lead out of the folder of the archive, and about content of an extreme size.
- **Extraction:** To unpack an archive, use [Valise](https://github.com/seijikohara/valise).
- **Limits:** The list contains up to 100,000 entries. For a compressed tar archive of more than 50 MB, select **List**.

### Folder Sizes

The tool shows which folders and which types of files use the space in a folder. Select **Measure** to start.

### Duplicate Files

The tool finds files with the same content in the selected folders, and can move the copies to the Trash. For the steps, read [Move duplicate files to the Trash](#move-duplicate-files-to-the-trash).

### File Watch

The tool shows the created, changed, renamed, and deleted files in a folder, from **Start** until **Stop**.

- **Ignore:** Type names such as `*.tmp, .git` to ignore the changes of the files.
- **Limits:** The folder can contain up to 500,000 items. The watch stops after 10,000 changes.

### Disks

The tool lists the volumes of your Mac with their format, their size, and their free space.

- **APFS:** Volumes on one disk share their space, and the used space includes all volumes of the disk.

### Path

The tool shows the parts of a path, and writes the path for a shell, as a URL, and relative to another folder. Type one path in each line to get a table.

### Image

The tool converts and resizes images, and removes their metadata.

| Field | Choices |
| --- | --- |
| **Format** | Keep, PNG, JPEG, WebP, AVIF, TIFF, GIF, BMP, ICO |
| **Width**, **Height** | A size in pixels. The value 0 keeps the proportions. |
| **Fit** | Fit inside, fill and crop, or stretch |

- **Input:** The tool also reads HEIC images. **Keep** writes a HEIC image as JPEG, or as PNG if the image has transparent areas.
- **Several images:** The tool converts up to 200 images at once, and saves the new images in one ZIP archive.
- **Original:** The tool does not change the original file.

| Limit | Value |
| --- | --- |
| File | 1 GB |
| Image | 100 million pixels |
| Animation | 100 million pixels in all images together |
| Side of a new image | 65,535 pixels |

### QR Code

| Mode | Result |
| --- | --- |
| **Create** | A PNG and an SVG for a text, a Wi-Fi network, a contact, an e-mail, or a phone number |
| **Read** | The content of each QR code in an image |

- **Size:** A new code has 32 to 4,096 pixels per side.
- **Warnings:** A caution appears if a camera can fail to read the code, such as for colors with a low contrast.
- **Wi-Fi:** The image contains the password of the network. Each person with the image can read the password.

## Change files safely

### Move duplicate files to the Trash

1. In **Duplicate Files**, select one or more folders.
2. In **Keep**, select the file that stays in each group: the oldest file, the newest file, or the file with the shortest path.
3. Select **Search**. Kogu selects the other files of each group.
4. Check the selected files.
5. Select **Move to Trash…**.
6. Read the names and the size of the files in the question, and then select **Move to Trash**.

> [!CAUTION]
> If you select all files of a group, no copy stays outside the Trash. Kogu shows a warning before you move the files.

- **Second check:** Kogu compares the complete content of the files again before the move. If a file is different, Kogu stops, and the other files stay in their folders.
- **Remaining gap:** Kogu cannot see a change in the short time between the check and the move of a file.
- **Files without a selection:** Kogu selects no file in a Git repository, in a hidden folder, or in a folder of macOS or an app. Kogu also selects no file with several hard links. You can select the files yourself.
- **Packages:** Kogu does not search inside packages, such as apps, because an app needs all its files.
- **Limit:** The list contains up to 10,000 files.

### Save a file in the Hex Editor

- **Failure:** If a save stops or fails, the file keeps its old content.
- **Change by another program:** Kogu checks whether the file still has the opened content. If not, Kogu offers only the steps that lose no changes without your confirmation.
- **Locked file:** Kogu does not save a locked file. Unlock the file in the Finder, or save the content with another name.
- **Hard links:** The other names of the file keep the old content. A message tells you about the names after the save.
- **Unsaved changes:** Kogu asks before you quit the app or open another file.
- **During a save:** Kogu opens no other file until the save ends. If you quit the app, Kogu asks whether to stop the save. A stopped save does not change the file.

### Remove personal data from an image

The switch **Remove metadata** in the tool [Image](#image) is on by default. The new file does not contain the camera, the date, the location, and the texts of the original.

- **If you keep the metadata:** The new file contains the data that its format supports. A caution names the lost data, such as the author.
- **Small preview:** If you keep the metadata, the private data of a camera can still contain a small image of the original. A cropped area can stay visible in the small image.
- **Visible content:** The tool does not change the picture itself, such as a face or a sign.

## Control the use of the network

Kogu has no usage statistics, and does not look for updates. Only five tools use the network.

| Tool | Contact | Start |
| --- | --- | --- |
| DNS | The selected name server | **Look up** |
| HTTP Request | The server of the URL, and the servers of its redirects | **Send** |
| TLS Certificate | The server | **Check** |
| WebSocket | The server of the URL | **Connect** |
| Webhook Receiver | None. Other programs contact Kogu. | **Start** |

- **Recognition:** Kogu contacts no server when you paste a URL or a domain.
- **Trust check:** For a TLS certificate, macOS can contact the authority of the certificate.
- **Local network:** macOS asks for a permission before the first connection to a device in your network.

> [!WARNING]
> If you select **All network interfaces** in the Webhook Receiver, each device in your network can send requests to your Mac. The default is **This Mac only**.

If you turn off **Check certificate** in HTTP Request, Kogu accepts each certificate. Another computer can then read and change the request, so use the setting only for your own servers.

## Change the settings

Press <kbd>⌘,</kbd> to open the settings. A change applies at once.

- **Search:** Type a word in the search field to find a setting.
- **Pages:** Select a page in the list next to the settings.

| Page | Setting | Choices | Default |
| --- | --- | --- | --- |
| **Appearance** | **Colors** | Match macOS, Light, Dark | Match macOS |
| **Appearance** | **Text size** | 12 to 22 | 16 |
| **Tools** | **Wrap long lines** | On, off | On |
| **Tools** | **Recent tools** | **Clear** empties the list of the start page | |

## Keyboard shortcuts

Press <kbd>⌘/</kbd> in Kogu to see the list of keys.

| Task | Keys |
| --- | --- |
| Open the start page | <kbd>⌘N</kbd> |
| Open the start page with the clipboard | <kbd>⇧⌘V</kbd> |
| Find a tool or a command | <kbd>⌘K</kbd> |
| Run, stop | <kbd>⌘⏎</kbd>, <kbd>⌘.</kbd> |
| Copy the first value of the result | <kbd>⇧⌘C</kbd> |
| Find in the result | <kbd>⌘F</kbd> |
| Load an example | <kbd>⌥⌘E</kbd> |
| Clear the fields | <kbd>⇧⌘⌫</kbd> |
| Next mode, previous mode | <kbd>⌃⇥</kbd>, <kbd>⌃⇧⇥</kbd> |
| Add or remove a favorite | <kbd>⌘D</kbd> |
| Show or hide the sidebar | <kbd>⌘\\</kbd> |
| Go to the sidebar | <kbd>⌥⌘F</kbd> |
| Wrap or unwrap lines | <kbd>⌥⌘W</kbd> |
| Larger, smaller, original text size | <kbd>⌘+</kbd>, <kbd>⌘-</kbd>, <kbd>⌘0</kbd> |
| Open the settings | <kbd>⌘,</kbd> |
| Close the window, and quit Kogu | <kbd>⌘W</kbd> |

| Task in the sidebar | Keys |
| --- | --- |
| Next row, previous row | <kbd>↓</kbd>, <kbd>↑</kbd> |
| First row, last row | <kbd>Home</kbd>, <kbd>End</kbd> |
| Open a tool, or close or open a group | <kbd>⏎</kbd> or <kbd>Space</kbd> |
| Open a group, close a group | <kbd>→</kbd>, <kbd>←</kbd> |

| Task in the Hex Editor | Keys |
| --- | --- |
| Save, save with another name | <kbd>⌘S</kbd>, <kbd>⇧⌘S</kbd> |
| Undo, redo | <kbd>⌘Z</kbd>, <kbd>⇧⌘Z</kbd> |
| Find, next place, previous place | <kbd>⌘F</kbd>, <kbd>⌘G</kbd>, <kbd>⇧⌘G</kbd> |
| Go to a position | <kbd>⌘L</kbd> |
| Change between numbers and characters | <kbd>⇥</kbd> |

## Solve a problem

| Problem | Solution |
| --- | --- |
| No tool recognizes the value. | Select **Choose a tool…**, or press <kbd>⌘K</kbd>, and type a topic. |
| Kogu cannot read a file. | Check the permissions of the file in the Finder. If macOS asked for access to the folder, open **System Settings** > **Privacy & Security** > **Files & Folders**, and turn on the access for **Kogu**. |
| A tool cannot connect to a device in your network. | Open **System Settings** > **Privacy & Security** > **Local Network**, and turn on **Kogu**. |
| A file is not UTF-8 text. | Open the file in [Text Encoding](#text-encoding), and pass the text to the next tool. |
| The window shows only the first part of a long line. | Copy or save the text. Kogu shows the first 1 MB of a text with long lines, and copies and saves the complete text. |
| The search is not available in a field. | The text has a line of more than 50,000 characters. Format the text in a tool such as [Structured Data](#structured-data), and search in the result. |
| A tool does not start after a change of a field. | Select the button of the tool, or press <kbd>⌘⏎</kbd>. Tools for long work and tools that use the network do not run after a change. |
| You cannot change the fields of a connection or a watch. | Select **Disconnect** or **Stop**, and then change the fields. |
| macOS does not open Kogu. | Read [Approve the app](../README.md#approve-the-app). |

Report another problem in the [issues of the repository](https://github.com/seijikohara/kogu/issues). Remove personal data and secret values from the report.

## What Kogu stores

macOS stores the data of Kogu in the preferences with the name `io.github.seijikohara.kogu`.

| Data | Content |
| --- | --- |
| Settings | The colors, the text size, and the wrap of long lines |
| Lists | The favorites, and the names of the last eight tools |
| Window | The size, the position, and the state of the sidebar |

- **Values:** Kogu does not store a value or a result. Kogu loses the values of all tools when you quit the app.
- **Lock file:** The file `io.github.seijikohara.kogu.lock` in the temporary folder of your account (`$TMPDIR`) contains the process ID of the running app. Kogu locks the file, and therefore runs only once.
- **Other files:** Kogu writes other files only when you save a result or a change in the Hex Editor.
- **Logs:** The logs of Kogu do not contain your values.
