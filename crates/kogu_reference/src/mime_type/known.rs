//! The usual types with their descriptions.
//!
//! The names follow the registry of the IANA if the registry contains the format. A
//! description also names the types that are known to be outside the registry.

/// A type, its extensions with spaces between them, and its description.
pub type Known = (&'static str, &'static str, &'static str);

pub const TEXT: &[Known] = &[
    ("text/calendar", "ics ifb", "Calendar entries (iCalendar)"),
    ("text/css", "css", "CSS style sheet"),
    ("text/csv", "csv", "Table with commas between the values"),
    (
        "text/event-stream",
        "",
        "Stream of server-sent events, not registered",
    ),
    ("text/html", "html htm", "HTML page"),
    ("text/javascript", "js mjs cjs", "JavaScript code"),
    ("text/markdown", "md markdown", "Markdown text"),
    ("text/plain", "txt text log conf ini", "Plain text"),
    ("text/richtext", "rtx", "Rich text of early e-mail programs"),
    (
        "text/tab-separated-values",
        "tsv",
        "Table with tabs between the values",
    ),
    ("text/turtle", "ttl", "RDF data (Turtle)"),
    ("text/uri-list", "uri uris urls", "List of addresses"),
    ("text/vcard", "vcf vcard", "Contacts (vCard)"),
    ("text/vtt", "vtt", "Subtitles for web videos (WebVTT)"),
    (
        "text/x-c",
        "c h cc cpp hpp",
        "C or C++ code, not registered",
    ),
    (
        "text/x-diff",
        "diff patch",
        "Differences between files, not registered",
    ),
    ("text/x-go", "go", "Go code, not registered"),
    ("text/x-java-source", "java", "Java code, not registered"),
    ("text/x-kotlin", "kt kts", "Kotlin code, not registered"),
    ("text/x-python", "py", "Python code, not registered"),
    ("text/x-ruby", "rb", "Ruby code, not registered"),
    ("text/x-rust", "rs", "Rust code, not registered"),
    ("text/x-swift", "swift", "Swift code, not registered"),
    (
        "text/xml",
        "xml",
        "XML document, an alias of application/xml",
    ),
];

pub const IMAGES: &[Known] = &[
    ("image/apng", "apng", "Animated PNG image"),
    ("image/avif", "avif", "AVIF image"),
    ("image/bmp", "bmp dib", "Bitmap image of Windows"),
    ("image/gif", "gif", "GIF image, often animated"),
    ("image/heic", "heic", "HEIC photo of an iPhone"),
    ("image/heif", "heif", "HEIF photo"),
    ("image/jp2", "jp2 jpg2", "JPEG 2000 image"),
    ("image/jpeg", "jpg jpeg jpe jfif", "JPEG photo"),
    ("image/jxl", "jxl", "JPEG XL image"),
    ("image/png", "png", "PNG image"),
    ("image/svg+xml", "svg svgz", "SVG drawing"),
    ("image/tiff", "tif tiff", "TIFF image"),
    ("image/vnd.adobe.photoshop", "psd", "Photoshop document"),
    (
        "image/vnd.microsoft.icon",
        "ico",
        "Icon of a website or of Windows",
    ),
    ("image/webp", "webp", "WebP image"),
    ("image/x-icon", "ico", "Icon of a website, not registered"),
];

pub const MEDIA: &[Known] = &[
    ("audio/aac", "aac adts", "AAC audio"),
    ("audio/flac", "flac", "FLAC audio without loss"),
    (
        "audio/midi",
        "mid midi",
        "Musical notes (MIDI), not registered",
    ),
    ("audio/mp4", "m4a mp4a", "AAC audio in an MP4 file"),
    ("audio/mpeg", "mp3 mpga mp2", "MP3 audio"),
    ("audio/ogg", "ogg oga opus", "Vorbis or Opus audio"),
    (
        "audio/wav",
        "wav",
        "Audio without compression (WAV), not registered",
    ),
    ("audio/webm", "weba", "WebM audio, not registered"),
    (
        "audio/aiff",
        "aif aiff aifc",
        "Audio without compression (AIFF), not registered",
    ),
    ("font/collection", "ttc", "Collection of TrueType fonts"),
    ("font/otf", "otf", "OpenType font"),
    ("font/ttf", "ttf", "TrueType font"),
    ("font/woff", "woff", "Web font (WOFF)"),
    ("font/woff2", "woff2", "Web font (WOFF 2)"),
    ("model/gltf+json", "gltf", "3D model (glTF)"),
    ("model/gltf-binary", "glb", "3D model as binary data (glTF)"),
    ("model/obj", "obj", "3D model (Wavefront)"),
    ("model/stl", "stl", "3D model for a printer (STL)"),
    (
        "model/vnd.usdz+zip",
        "usdz",
        "3D model for Apple devices (USDZ)",
    ),
    (
        "video/3gpp",
        "3gp 3gpp",
        "Video of an old mobile phone (3GPP)",
    ),
    (
        "video/mp2t",
        "ts m2ts",
        "Part of a video stream (MPEG transport stream)",
    ),
    ("video/mp4", "mp4 mp4v mpg4 m4v", "MP4 video"),
    ("video/mpeg", "mpeg mpg mpe m1v m2v", "MPEG video"),
    ("video/ogg", "ogv", "Ogg video"),
    ("video/quicktime", "mov qt", "QuickTime video"),
    ("video/webm", "webm", "WebM video, not registered"),
    ("video/matroska", "mkv", "Matroska video"),
    ("video/x-msvideo", "avi", "AVI video, not registered"),
];

pub const MESSAGES: &[Known] = &[
    ("message/http", "", "HTTP request or response"),
    ("message/rfc822", "eml mime", "E-mail message"),
    (
        "multipart/alternative",
        "",
        "Several forms of the same content, such as in an e-mail",
    ),
    ("multipart/byteranges", "", "Several parts of a file"),
    ("multipart/form-data", "", "Fields and files of a form"),
    (
        "multipart/mixed",
        "",
        "Several contents, such as an e-mail with attachments",
    ),
    (
        "multipart/related",
        "",
        "Contents that belong together, such as a page with images",
    ),
];

pub const DATA: &[Known] = &[
    ("application/atom+xml", "atom", "News feed (Atom)"),
    ("application/cbor", "cbor", "Binary data (CBOR)"),
    (
        "application/dns-message",
        "",
        "DNS message for DNS over HTTPS",
    ),
    (
        "application/geo+json",
        "geojson",
        "Geographic data (GeoJSON)",
    ),
    ("application/gpx+xml", "gpx", "GPS track, not registered"),
    (
        "application/graphql",
        "graphql gql",
        "GraphQL query, not registered",
    ),
    (
        "application/graphql-response+json",
        "",
        "Response of a GraphQL server, not registered",
    ),
    (
        "application/grpc",
        "",
        "Message of a gRPC call, not registered",
    ),
    ("application/json", "json map", "JSON data"),
    (
        "application/json-patch+json",
        "",
        "Changes to JSON data (RFC 6902)",
    ),
    (
        "application/json-seq",
        "",
        "Sequence of JSON values (RFC 7464)",
    ),
    (
        "application/json5",
        "json5",
        "JSON data with comments (JSON5), not registered",
    ),
    (
        "application/jsonl",
        "jsonl",
        "One JSON value per line (JSON Lines), not registered",
    ),
    ("application/jwt", "jwt", "JSON Web Token"),
    ("application/ld+json", "jsonld", "Linked data (JSON-LD)"),
    (
        "application/manifest+json",
        "webmanifest",
        "Description of a web app",
    ),
    (
        "application/merge-patch+json",
        "",
        "Changes to JSON data (RFC 7396)",
    ),
    (
        "application/msgpack",
        "msgpack",
        "Binary data (MessagePack), not registered",
    ),
    (
        "application/openapi+json",
        "",
        "Description of an HTTP interface as JSON (OpenAPI), not registered",
    ),
    (
        "application/openapi+yaml",
        "",
        "Description of an HTTP interface as YAML (OpenAPI), not registered",
    ),
    (
        "application/problem+json",
        "",
        "Error of an HTTP interface as JSON (RFC 9457)",
    ),
    (
        "application/problem+xml",
        "",
        "Error of an HTTP interface as XML (RFC 9457)",
    ),
    ("application/protobuf", "", "Protocol Buffers message"),
    ("application/rdf+xml", "rdf owl", "RDF data as XML"),
    (
        "application/rss+xml",
        "rss",
        "News feed (RSS), not registered",
    ),
    ("application/schema+json", "", "JSON Schema, not registered"),
    ("application/soap+xml", "", "SOAP message"),
    ("application/sql", "sql", "SQL commands"),
    ("application/toml", "toml", "Settings (TOML)"),
    (
        "application/vnd.apache.arrow.file",
        "arrow",
        "Table of Apache Arrow",
    ),
    (
        "application/vnd.apache.parquet",
        "parquet",
        "Table of Apache Parquet",
    ),
    (
        "application/vnd.api+json",
        "",
        "Data of an HTTP interface (JSON:API)",
    ),
    (
        "application/vnd.google-earth.kml+xml",
        "kml",
        "Geographic data (KML)",
    ),
    (
        "application/vnd.sqlite3",
        "sqlite sqlite3 db",
        "SQLite database",
    ),
    (
        "application/x-ndjson",
        "ndjson",
        "One JSON value per line, not registered",
    ),
    (
        "application/x-www-form-urlencoded",
        "",
        "Fields of a form, encoded like a query",
    ),
    ("application/xhtml+xml", "xhtml xht", "HTML page as XML"),
    ("application/xml", "xml xsd xsl", "XML document"),
    (
        "application/xml-dtd",
        "dtd",
        "Rules for an XML document (DTD)",
    ),
    (
        "application/xslt+xml",
        "xslt",
        "Conversion of an XML document (XSLT)",
    ),
    ("application/yaml", "yaml yml", "YAML data (RFC 9512)"),
];

pub const PROGRAMS: &[Known] = &[
    (
        "application/dash+xml",
        "mpd",
        "Playlist of a video stream (MPEG-DASH)",
    ),
    (
        "application/ecmascript",
        "",
        "JavaScript code, an obsolete name",
    ),
    ("application/java-archive", "jar war ear", "Java program"),
    (
        "application/javascript",
        "",
        "JavaScript code, an obsolete name",
    ),
    ("application/octet-stream", "bin", "Any binary data"),
    ("application/ogg", "ogx", "Ogg data"),
    (
        "application/pem-certificate-chain",
        "",
        "Certificates as PEM text",
    ),
    (
        "application/pgp-encrypted",
        "pgp gpg",
        "Encrypted message (OpenPGP)",
    ),
    ("application/pgp-signature", "sig", "Signature (OpenPGP)"),
    (
        "application/pkcs10",
        "p10 csr",
        "Request for a certificate (PKCS #10)",
    ),
    ("application/pkcs8", "p8", "Private key (PKCS #8)"),
    ("application/pkix-cert", "cer", "Certificate (X.509)"),
    (
        "application/pkix-crl",
        "crl",
        "List of revoked certificates",
    ),
    (
        "application/typescript",
        "ts tsx mts cts",
        "TypeScript code, not registered",
    ),
    (
        "application/vnd.android.package-archive",
        "apk",
        "Android app",
    ),
    (
        "application/vnd.apple.mpegurl",
        "m3u8",
        "Playlist of a video stream (HLS)",
    ),
    (
        "application/vnd.microsoft.portable-executable",
        "exe dll",
        "Windows program",
    ),
    (
        "application/vnd.oci.image.manifest.v1+json",
        "",
        "Description of a container image (OCI)",
    ),
    (
        "application/vnd.tcpdump.pcap",
        "pcap cap",
        "Recorded network packets",
    ),
    ("application/wasm", "wasm", "WebAssembly program"),
    (
        "application/x-apple-diskimage",
        "dmg",
        "Disk image of macOS, not registered",
    ),
    ("application/x-httpd-php", "php", "PHP code, not registered"),
    (
        "application/x-iso9660-image",
        "iso",
        "Image of a CD or DVD, not registered",
    ),
    (
        "application/x-pem-file",
        "pem",
        "Keys or certificates as PEM text, not registered",
    ),
    (
        "application/x-pkcs12",
        "p12 pfx",
        "Certificates with keys (PKCS #12), not registered",
    ),
    (
        "application/x-sh",
        "sh bash zsh",
        "Shell script, not registered",
    ),
];

pub const DOCUMENTS: &[Known] = &[
    ("application/epub+zip", "epub", "E-book (EPUB)"),
    ("application/msword", "doc dot", "Word document before 2007"),
    ("application/pdf", "pdf", "PDF document"),
    ("application/postscript", "ps eps ai", "PostScript document"),
    ("application/rtf", "rtf", "Rich text document"),
    (
        "application/vnd.ms-excel",
        "xls xlt",
        "Excel spreadsheet before 2007",
    ),
    (
        "application/vnd.ms-powerpoint",
        "ppt pps pot",
        "PowerPoint presentation before 2007",
    ),
    (
        "application/vnd.oasis.opendocument.presentation",
        "odp",
        "OpenDocument presentation",
    ),
    (
        "application/vnd.oasis.opendocument.spreadsheet",
        "ods",
        "OpenDocument spreadsheet",
    ),
    (
        "application/vnd.oasis.opendocument.text",
        "odt",
        "OpenDocument text",
    ),
    (
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "pptx",
        "PowerPoint presentation",
    ),
    (
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "xlsx",
        "Excel spreadsheet",
    ),
    (
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "docx",
        "Word document",
    ),
    ("application/gzip", "gz tgz", "File with gzip compression"),
    ("application/vnd.rar", "rar", "RAR archive"),
    (
        "application/x-7z-compressed",
        "7z",
        "7-Zip archive, not registered",
    ),
    (
        "application/x-brotli",
        "br",
        "File with Brotli compression, not registered",
    ),
    (
        "application/x-bzip2",
        "bz2",
        "File with bzip2 compression, not registered",
    ),
    (
        "application/x-tar",
        "tar",
        "Archive without compression, not registered",
    ),
    (
        "application/x-xz",
        "xz",
        "File with xz compression, not registered",
    ),
    ("application/zip", "zip", "ZIP archive"),
    ("application/zstd", "zst", "File with Zstandard compression"),
];
