//! The registered codes from 500 to 599.

use super::status::{
    Cache::{Default, Explicit, Never},
    Repeat::{AfterChange, Idempotent, Later},
    Status, registered as code,
};

pub const CODES: &[Status] = &[
    code(
        500,
        "Internal Server Error",
        "RFC 9110, section 15.6.1",
        Explicit,
        Idempotent,
        [
            "The server failed, and has no more exact code.",
            "The application has an error that it does not handle.",
            "Find the error in the log of the application at the time of the request.",
        ],
    ),
    code(
        501,
        "Not Implemented",
        "RFC 9110, section 15.6.2",
        Default,
        AfterChange,
        [
            "The server does not support the method for any resource.",
            "The method is unknown, or the function is not complete.",
            "Use another method, or update the server.",
        ],
    ),
    code(
        502,
        "Bad Gateway",
        "RFC 9110, section 15.6.3",
        Explicit,
        Idempotent,
        [
            "A proxy received a wrong response from the server behind it.",
            "The application crashed, does not listen on the port, or closed the connection.",
            "Check that the application runs, and that the proxy uses the correct host and port.",
        ],
    ),
    code(
        503,
        "Service Unavailable",
        "RFC 9110, section 15.6.4",
        Explicit,
        Later,
        [
            "The server cannot process the request now.",
            "The server has too much load, starts, or is in maintenance.",
            "Wait, and check the health checks and the capacity of the servers.",
        ],
    ),
    code(
        504,
        "Gateway Timeout",
        "RFC 9110, section 15.6.5",
        Explicit,
        Idempotent,
        [
            "A proxy did not receive a response from the server behind it in time.",
            "A database query is slow, or a firewall blocks the connection.",
            "Find the slow step, and compare the time limits of the proxy and the application.",
        ],
    ),
    code(
        505,
        "HTTP Version Not Supported",
        "RFC 9110, section 15.6.6",
        Explicit,
        AfterChange,
        [
            "The server does not support the version of HTTP in the request.",
            "The first line of the request is wrong, for example because of a space in the path.",
            "Encode the path, or select another version of HTTP.",
        ],
    ),
    code(
        506,
        "Variant Also Negotiates",
        "RFC 2295, section 8.1",
        Explicit,
        AfterChange,
        [
            "The server cannot select a form of the content, because its settings form a circle.",
            "A selected form of the content also has several forms.",
            "Correct the content negotiation in the settings of the server.",
        ],
    ),
    code(
        507,
        "Insufficient Storage",
        "RFC 4918, section 11.5",
        Explicit,
        Later,
        [
            "The server has not enough space for the request.",
            "The disk or the quota of the account is full.",
            "Delete files, or increase the quota.",
        ],
    ),
    code(
        508,
        "Loop Detected",
        "RFC 5842, section 7.2",
        Explicit,
        AfterChange,
        [
            "The server found a circle while it processed the request.",
            "A WebDAV collection contains itself.",
            "Remove the link that closes the circle.",
        ],
    ),
    code(
        510,
        "Not Extended",
        "RFC 2774, section 7",
        Explicit,
        AfterChange,
        [
            "The request needs an extension of HTTP. The code is obsolete.",
            "The server uses the experimental extension framework.",
            "Add the extension that the response describes.",
        ],
    ),
    code(
        511,
        "Network Authentication Required",
        "RFC 6585, section 6",
        Never,
        AfterChange,
        [
            "The network needs a login before it permits the access to the internet.",
            "A Wi-Fi network in a hotel or an airport shows its login page.",
            "Open a web page in the browser, and sign in to the network.",
        ],
    ),
];
