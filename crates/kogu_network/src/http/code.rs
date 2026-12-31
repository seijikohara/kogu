//! The code that sends the same request.

use kogu_tool::{Choice, Language, Report, Text, Tone};

use super::request::{Authentication, Body, KEY_HEADER, Request, form};
use crate::shell;

/// The languages of the code.
pub const LANGUAGES: &[Choice] = &[
    Choice::new("curl", "cURL"),
    Choice::new("httpie", "HTTPie"),
    Choice::new("javascript", "JavaScript fetch"),
    Choice::new("python", "Python requests"),
    Choice::new("go", "Go"),
    Choice::new("rust", "Rust"),
];

/// A value that can depend on a variable. The code never contains a secret.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Value {
    /// The value itself.
    Text(String),
    /// A text, and the name of the variable after it.
    Variable(&'static str, String),
}

/// The parts of a request that all languages need.
struct Parts<'a> {
    request: &'a Request,
    headers: Vec<(String, Value)>,
    /// The names of the variables that the user sets.
    variables: Vec<String>,
    /// Whether the user asks for a compressed answer. The headers do not contain the value,
    /// because a program then shows the compressed bytes.
    is_compressed: bool,
}

const TOKEN: &str = "TOKEN";
const PASSWORD: &str = "PASSWORD";
const API_KEY: &str = "API_KEY";

/// Writes the code for a request.
pub fn report(request: &Request, language: &str) -> Report {
    let parts = Parts::new(request);
    let needs_reason = parts.is_compressed && language != "curl";
    let (code, title, language) = match language {
        "httpie" => (httpie(&parts), "HTTPie", Language::Shell),
        "javascript" => (javascript(&parts), "JavaScript fetch", Language::JavaScript),
        "python" => (python(&parts), "Python requests", Language::Python),
        "go" => (go(&parts), "Go", Language::Go),
        "rust" => (rust(&parts), "Rust", Language::Rust),
        _ => (curl(&parts), "cURL", Language::Shell),
    };
    let mut report = Report::new().with(Text::new(title, code, language, "request"));
    if !parts.variables.is_empty() {
        let text = format!(
            "Set the environment variables of the code before you run it: {}.",
            parts.variables.join(", ")
        );
        report = report.note(Tone::Plain, text);
    }
    if needs_reason {
        let text = "The code does not contain the header Accept-Encoding, because the library selects the methods that it can decompress.";
        report = report.note(Tone::Plain, text);
    }
    if !request.checks_certificate && request.url.scheme() == "https" {
        let text = "The code does not check the certificate of the server.";
        report = report.note(Tone::Bad, text);
    }
    report
}

impl<'a> Parts<'a> {
    fn new(request: &'a Request) -> Self {
        let mut headers = Vec::new();
        let mut variables = Vec::new();
        let mut is_compressed = false;
        match &request.authentication {
            Authentication::None => {}
            Authentication::Bearer(_) => variables.push(TOKEN.to_owned()),
            Authentication::Basic { .. } => variables.push(PASSWORD.to_owned()),
            Authentication::Key { .. } => variables.push(API_KEY.to_owned()),
        }
        for (name, value) in &request.headers {
            if name.eq_ignore_ascii_case("accept-encoding") && permits_compression(value) {
                is_compressed = true;
                continue;
            }
            let value = if request.is_secret(name) {
                let variable = variable(name, &variables);
                variables.push(variable.clone());
                Value::Variable("", variable)
            } else {
                Value::Text(value.clone())
            };
            headers.push((name.clone(), value));
        }
        if let Authentication::Key { header, .. } = &request.authentication {
            let header = if header.is_empty() {
                KEY_HEADER
            } else {
                header
            };
            headers.push((header.to_owned(), Value::Variable("", API_KEY.to_owned())));
        }
        if let Some(media_type) = request.media_type() {
            headers.push((
                "Content-Type".to_owned(),
                Value::Text(media_type.to_owned()),
            ));
        }
        Self {
            request,
            headers,
            variables,
            is_compressed,
        }
    }

    /// Returns all headers, with the token as a header.
    fn with_token(&self) -> Vec<(String, Value)> {
        let mut headers = self.headers.clone();
        if matches!(self.request.authentication, Authentication::Bearer(_)) {
            let value = Value::Variable("Bearer ", TOKEN.to_owned());
            headers.insert(0, ("Authorization".to_owned(), value));
        }
        headers
    }

    /// Returns the name of the user for the method Basic.
    fn user(&self) -> Option<&str> {
        match &self.request.authentication {
            Authentication::Basic { user, .. } => Some(user),
            _ => None,
        }
    }

    /// Returns the body as a text. A file has no text.
    fn text(&self) -> Option<String> {
        match &self.request.body {
            Body::Form(pairs) => Some(form(pairs)),
            Body::Text(text, _) => Some(text.clone()),
            Body::None | Body::File(..) => None,
        }
    }

    fn file(&self) -> Option<String> {
        match &self.request.body {
            Body::File(file, _) => Some(file.display().to_string()),
            _ => None,
        }
    }

    fn skips_check(&self) -> bool {
        !self.request.checks_certificate
    }
}

/// Returns the name of a variable for a header. Each header needs its own value.
fn variable(header: &str, used: &[String]) -> String {
    let mut name: String = header
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        name.insert(0, '_');
    }
    let mut unique = name.clone();
    let mut number = 1;
    while used.contains(&unique) {
        number += 1;
        unique = format!("{name}_{number}");
    }
    unique
}

/// Returns whether the value of the header `Accept-Encoding` contains a method. `identity`
/// means no compression, and the weight zero forbids a method.
fn permits_compression(value: &str) -> bool {
    value.split(',').any(|item| {
        let (method, weight) = item.split_once(';').unwrap_or((item, ""));
        let weight = weight.trim().strip_prefix("q=").unwrap_or("1");
        let is_forbidden = weight.parse().is_ok_and(|weight: f32| weight == 0.0);
        let method = method.trim();
        !method.is_empty() && !method.eq_ignore_ascii_case("identity") && !is_forbidden
    })
}

/// Writes a text for a shell with `"`, so the shell replaces the variable at its end.
fn shell_variable(text: &str, variable: &str) -> String {
    let mut quoted = String::from("\"");
    for character in text.chars() {
        if matches!(character, '"' | '\\' | '$' | '`') {
            quoted.push('\\');
        }
        quoted.push(character);
    }
    format!("{quoted}${variable}\"")
}

/// Writes a text with escapes that JavaScript, Python, and Go read in the same way.
fn literal(text: &str) -> String {
    let mut quoted = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            _ if character.is_control() => {
                quoted.push_str(&format!("\\u{:04x}", u32::from(character)));
            }
            _ => quoted.push(character),
        }
    }
    quoted.push('"');
    quoted
}

fn curl(parts: &Parts<'_>) -> String {
    let request = parts.request;
    let mut words = Vec::new();
    if shell::has_pattern(request.url.as_str()) {
        words.push("--globoff".to_owned());
    }
    let default = if request.body == Body::None {
        "GET"
    } else {
        "POST"
    };
    match request.method {
        // `--request HEAD` waits for a body that never arrives.
        "HEAD" if request.body == Body::None => words.push("--head".to_owned()),
        method if method != default => words.push(format!("--request {method}")),
        _ => {}
    }
    words.push(shell::quote(request.url.as_str()));
    if let Some(user) = parts.user() {
        let user = shell_variable(&format!("{user}:"), PASSWORD);
        words.push(format!("--user {user}"));
    }
    for (name, value) in parts.with_token() {
        words.push(match value {
            // cURL sends a header without a value only with a semicolon.
            Value::Text(value) if value.is_empty() => {
                format!("--header {}", shell::quote(&format!("{name};")))
            }
            Value::Text(value) => {
                format!("--header {}", shell::quote(&format!("{name}: {value}")))
            }
            Value::Variable(start, variable) => {
                let line = shell_variable(&format!("{name}: {start}"), &variable);
                format!("--header {line}")
            }
        });
    }
    if let Some(text) = parts.text() {
        words.push(format!("--data-raw {}", shell::quote(&text)));
    } else if let Some(file) = parts.file() {
        words.push(format!(
            "--data-binary {}",
            shell::quote(&format!("@{file}"))
        ));
    }
    if parts.is_compressed {
        words.push("--compressed".to_owned());
    }
    if request.follows_redirects {
        words.push("--location".to_owned());
    }
    if parts.skips_check() {
        words.push("--insecure".to_owned());
    }
    format!("curl {}\n", words.join(" \\\n  "))
}

fn httpie(parts: &Parts<'_>) -> String {
    let request = parts.request;
    let mut words = Vec::new();
    if request.follows_redirects {
        words.push("--follow".to_owned());
    }
    if parts.skips_check() {
        words.push("--verify=no".to_owned());
    }
    if let Some(user) = parts.user() {
        let user = shell_variable(&format!("{user}:"), PASSWORD);
        words.push(format!("--auth {user}"));
    }
    if let Some(text) = parts.text() {
        words.push(format!("--raw {}", shell::quote(&text)));
    } else if parts.file().is_none() {
        words.push("--ignore-stdin".to_owned());
    }
    words.push(format!(
        "{} {}",
        request.method,
        shell::quote(request.url.as_str())
    ));
    for (name, value) in parts.with_token() {
        words.push(match value {
            Value::Text(value) if value.is_empty() => shell::quote(&format!("{name};")),
            // Without the escape, HTTPie reads a file for `:@`, and JSON for `:=`.
            Value::Text(value) if value.starts_with(['@', '=']) => {
                shell::quote(&format!("{name}:\\{value}"))
            }
            Value::Text(value) => shell::quote(&format!("{name}:{value}")),
            Value::Variable(start, variable) => {
                shell_variable(&format!("{name}:{start}"), &variable)
            }
        });
    }
    let mut code = format!("http {}", words.join(" \\\n  "));
    if let Some(file) = parts.file() {
        code.push_str(&format!(" \\\n  < {}", shell::quote(&file)));
    }
    code.push('\n');
    code
}

fn javascript(parts: &Parts<'_>) -> String {
    let request = parts.request;
    let mut code = String::new();
    if parts.file().is_some() {
        code.push_str("import { readFile } from \"node:fs/promises\";\n\n");
    }
    if parts.skips_check() {
        code.push_str("// fetch cannot skip the check of the certificate.\n");
    }
    code.push_str(&format!(
        "const response = await fetch({}, {{\n  method: {},\n",
        literal(request.url.as_str()),
        literal(request.method)
    ));
    let mut headers: Vec<_> = parts
        .with_token()
        .into_iter()
        .map(|(name, value)| {
            let value = match value {
                Value::Text(value) => literal(&value),
                Value::Variable("", variable) => format!("process.env.{variable}"),
                Value::Variable(start, variable) => {
                    format!("`{start}${{process.env.{variable}}}`")
                }
            };
            format!("    {}: {value},\n", literal(&name))
        })
        .collect();
    if let Some(user) = parts.user() {
        let user = literal(&format!("{user}:"));
        headers.insert(
            0,
            format!("    \"Authorization\": \"Basic \" + btoa({user} + process.env.{PASSWORD}),\n"),
        );
    }
    if !headers.is_empty() {
        code.push_str(&format!("  headers: {{\n{}  }},\n", headers.concat()));
    }
    if let Some(text) = parts.text() {
        code.push_str(&format!("  body: {},\n", literal(&text)));
    } else if let Some(file) = parts.file() {
        code.push_str(&format!("  body: await readFile({}),\n", literal(&file)));
    }
    if !request.follows_redirects {
        code.push_str("  redirect: \"manual\",\n");
    }
    code.push_str("});\nconsole.log(response.status, await response.text());\n");
    code
}

fn python(parts: &Parts<'_>) -> String {
    let request = parts.request;
    let mut code = String::new();
    if !parts.variables.is_empty() {
        code.push_str("import os\n\n");
    }
    code.push_str("import requests\n\nresponse = requests.request(\n");
    code.push_str(&format!(
        "    {},\n    {},\n",
        literal(request.method),
        literal(request.url.as_str())
    ));
    if let Some(user) = parts.user() {
        let user = literal(user);
        code.push_str(&format!("    auth=({user}, os.environ[\"{PASSWORD}\"]),\n"));
    }
    let headers: Vec<_> = parts
        .with_token()
        .into_iter()
        .map(|(name, value)| {
            let value = match value {
                Value::Text(value) => literal(&value),
                Value::Variable("", variable) => format!("os.environ[\"{variable}\"]"),
                Value::Variable(start, variable) => {
                    format!("{} + os.environ[\"{variable}\"]", literal(start))
                }
            };
            format!("        {}: {value},\n", literal(&name))
        })
        .collect();
    if !headers.is_empty() {
        code.push_str(&format!("    headers={{\n{}    }},\n", headers.concat()));
    }
    if let Some(text) = parts.text() {
        // `requests` encodes a text as Latin-1.
        let encoding = if text.is_ascii() { "" } else { ".encode()" };
        code.push_str(&format!("    data={}{encoding},\n", literal(&text)));
    } else if let Some(file) = parts.file() {
        code.push_str(&format!("    data=open({}, \"rb\"),\n", literal(&file)));
    }
    if !request.follows_redirects {
        code.push_str("    allow_redirects=False,\n");
    }
    if parts.skips_check() {
        code.push_str("    verify=False,\n");
    }
    code.push_str(")\nprint(response.status_code, response.text)\n");
    code
}

fn go(parts: &Parts<'_>) -> String {
    let request = parts.request;
    let mut imports = vec!["fmt", "io", "net/http"];
    let mut start = String::new();
    let body = if let Some(text) = parts.text() {
        imports.push("strings");
        format!("strings.NewReader({})", literal(&text))
    } else if let Some(file) = parts.file() {
        imports.push("os");
        start = format!(
            "\tbody, err := os.Open({})\n\tif err != nil {{\n\t\tpanic(err)\n\t}}\n\tdefer body.Close()\n",
            literal(&file)
        );
        "body".to_owned()
    } else {
        "nil".to_owned()
    };
    if !parts.variables.is_empty() {
        imports.push("os");
    }
    if parts.skips_check() {
        imports.push("crypto/tls");
    }
    imports.sort_unstable();
    imports.dedup();
    let imports: Vec<_> = imports
        .iter()
        .map(|name| format!("\t\"{name}\"\n"))
        .collect();

    let mut code = format!(
        "package main\n\nimport (\n{})\n\nfunc main() {{\n{start}",
        imports.concat()
    );
    code.push_str(&format!(
        "\trequest, err := http.NewRequest({}, {}, {body})\n\tif err != nil {{\n\t\tpanic(err)\n\t}}\n",
        literal(request.method),
        literal(request.url.as_str())
    ));
    for (name, value) in parts.with_token() {
        let value = match value {
            Value::Text(value) => literal(&value),
            Value::Variable("", variable) => format!("os.Getenv(\"{variable}\")"),
            Value::Variable(start, variable) => {
                format!("{}+os.Getenv(\"{variable}\")", literal(start))
            }
        };
        if name.eq_ignore_ascii_case("host") {
            code.push_str(&format!("\trequest.Host = {value}\n"));
        } else {
            let name = literal(&name);
            code.push_str(&format!("\trequest.Header.Add({name}, {value})\n"));
        }
    }
    if let Some(user) = parts.user() {
        let user = literal(user);
        code.push_str(&format!(
            "\trequest.SetBasicAuth({user}, os.Getenv(\"{PASSWORD}\"))\n"
        ));
    }
    let mut settings = String::new();
    if !request.follows_redirects {
        settings.push_str(
            "\t\tCheckRedirect: func(*http.Request, []*http.Request) error {\n\t\t\treturn http.ErrUseLastResponse\n\t\t},\n",
        );
    }
    if parts.skips_check() {
        settings.push_str(
            "\t\tTransport: &http.Transport{\n\t\t\tTLSClientConfig: &tls.Config{InsecureSkipVerify: true},\n\t\t},\n",
        );
    }
    if settings.is_empty() {
        code.push_str("\tclient := &http.Client{}\n");
    } else {
        code.push_str(&format!("\tclient := &http.Client{{\n{settings}\t}}\n"));
    }
    code.push_str(
        "\tresponse, err := client.Do(request)\n\tif err != nil {\n\t\tpanic(err)\n\t}\n\tdefer response.Body.Close()\n\tcontent, err := io.ReadAll(response.Body)\n\tif err != nil {\n\t\tpanic(err)\n\t}\n\tfmt.Println(response.Status, string(content))\n}\n",
    );
    code
}

fn rust(parts: &Parts<'_>) -> String {
    let request = parts.request;
    let mut code = String::from(
        "// Cargo.toml: reqwest = { version = \"0.13\", features = [\"blocking\"] }\n\nfn main() -> Result<(), Box<dyn std::error::Error>> {\n    let client = reqwest::blocking::Client::builder()",
    );
    let mut settings = String::new();
    if !request.follows_redirects {
        settings.push_str("\n        .redirect(reqwest::redirect::Policy::none())");
    }
    if parts.skips_check() {
        settings.push_str("\n        .danger_accept_invalid_certs(true)");
    }
    if !settings.is_empty() {
        settings.push_str("\n        ");
    }
    code.push_str(&format!(
        "{settings}.build()?;\n    let response = client\n        .request(reqwest::Method::{}, {:?})\n",
        request.method,
        request.url.as_str()
    ));
    if let Some(user) = parts.user() {
        code.push_str(&format!(
            "        .basic_auth({user:?}, Some(std::env::var(\"{PASSWORD}\")?))\n"
        ));
    }
    if matches!(request.authentication, Authentication::Bearer(_)) {
        code.push_str(&format!(
            "        .bearer_auth(std::env::var(\"{TOKEN}\")?)\n"
        ));
    }
    for (name, value) in &parts.headers {
        let value = match value {
            Value::Text(value) => format!("{value:?}"),
            Value::Variable(_, variable) => format!("std::env::var(\"{variable}\")?"),
        };
        code.push_str(&format!("        .header({name:?}, {value})\n"));
    }
    if let Some(text) = parts.text() {
        code.push_str(&format!("        .body({text:?})\n"));
    } else if let Some(file) = parts.file() {
        code.push_str(&format!("        .body(std::fs::File::open({file:?})?)\n"));
    }
    code.push_str(
        "        .send()?;\n    println!(\"{}\", response.status());\n    println!(\"{}\", response.text()?);\n    Ok(())\n}\n",
    );
    code
}
