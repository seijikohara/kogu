//! The codes that the registry of the IANA does not contain.

use super::status::{
    Repeat::{AfterChange, Idempotent, Later},
    Status, unregistered as code,
};

pub const CODES: &[Status] = &[
    code(
        419,
        "Page Expired",
        "Laravel, not registered",
        AfterChange,
        [
            "The CSRF token of a form is missing or expired.",
            "The session ended, or the form has no token.",
            "Load the page again, and add the token to the form.",
        ],
    ),
    code(
        420,
        "Enhance Your Calm",
        "Twitter, not registered",
        Later,
        [
            "The client sent too many requests.",
            "An old interface of Twitter limited the requests. New services use 429.",
            "Send fewer requests.",
        ],
    ),
    code(
        440,
        "Login Time-out",
        "Microsoft IIS, not registered",
        AfterChange,
        [
            "The session of the user expired.",
            "The user did nothing for a long time.",
            "Sign in again.",
        ],
    ),
    code(
        444,
        "No Response",
        "nginx, not registered",
        AfterChange,
        [
            "The server closed the connection without a response. Only its log has the code.",
            "A rule in the settings of nginx rejects the request.",
            "Find the rule with return 444 in the settings of nginx.",
        ],
    ),
    code(
        449,
        "Retry With",
        "Microsoft IIS, not registered",
        AfterChange,
        [
            "The server needs more information from the client.",
            "A required header or cookie is missing.",
            "Add the information that the response describes, and send the request again.",
        ],
    ),
    code(
        450,
        "Blocked by Windows Parental Controls",
        "Microsoft, not registered",
        AfterChange,
        [
            "The parental controls of Windows block the page.",
            "The account of the user has a filter for web pages.",
            "Ask the administrator of the account for the permission.",
        ],
    ),
    code(
        460,
        "Client Closed Connection",
        "AWS load balancer, not registered",
        Idempotent,
        [
            "The client closed the connection before the load balancer had a response.",
            "The time limit of the client is shorter than the response time of the application.",
            "Increase the time limit of the client, or make the application faster.",
        ],
    ),
    code(
        463,
        "Too Many Forwarded Addresses",
        "AWS load balancer, not registered",
        AfterChange,
        [
            "The X-Forwarded-For header contains more than 30 addresses.",
            "The request passes through too many proxies, or through a circle of proxies.",
            "Check the path of the request for a circle.",
        ],
    ),
    code(
        464,
        "Incompatible Protocol",
        "AWS load balancer, not registered",
        AfterChange,
        [
            "The version of HTTP in the request does not fit the target group.",
            "An HTTP/1.1 request goes to a target group for gRPC or HTTP/2.",
            "Select the same protocol version for the client and for the target group.",
        ],
    ),
    code(
        494,
        "Request Header Too Large",
        "nginx, not registered",
        AfterChange,
        [
            "The headers of the request are too large. The client receives the code 400.",
            "The cookies or a token are larger than the buffers of nginx.",
            "Delete the cookies, or increase large_client_header_buffers.",
        ],
    ),
    code(
        495,
        "SSL Certificate Error",
        "nginx, not registered",
        AfterChange,
        [
            "The certificate of the client is not valid.",
            "The certificate expired, or an unknown authority signed it.",
            "Use a certificate from the authority in ssl_client_certificate.",
        ],
    ),
    code(
        496,
        "SSL Certificate Required",
        "nginx, not registered",
        AfterChange,
        [
            "The client sent no certificate.",
            "The server uses mutual TLS, and the client has no certificate in its settings.",
            "Add the certificate and its key to the client.",
        ],
    ),
    code(
        497,
        "HTTP Request Sent to HTTPS Port",
        "nginx, not registered",
        AfterChange,
        [
            "The client sent an HTTP request to a port for HTTPS.",
            "The address starts with http:// but contains the port of HTTPS.",
            "Change the start of the address to https://.",
        ],
    ),
    code(
        498,
        "Invalid Token",
        "Esri ArcGIS, not registered",
        AfterChange,
        [
            "The token is wrong or expired.",
            "The client uses an old token of an ArcGIS server.",
            "Create a new token.",
        ],
    ),
    code(
        499,
        "Client Closed Request",
        "nginx, not registered",
        Idempotent,
        [
            "The client closed the connection before the server had a response. Only the log has the code.",
            "The application is slow, or the user left the page.",
            "Compare the time limit of the client with the response time of the application.",
        ],
    ),
    code(
        509,
        "Bandwidth Limit Exceeded",
        "cPanel, not registered",
        Later,
        [
            "The site used all of its permitted traffic.",
            "The hosting plan has a monthly limit.",
            "Wait for the next period, or increase the limit.",
        ],
    ),
    code(
        520,
        "Web Server Returned an Unknown Error",
        "Cloudflare, not registered",
        Idempotent,
        [
            "The origin server sent an empty or wrong response to Cloudflare.",
            "The application crashed, or its headers are too large.",
            "Read the log of the origin server at the time of the request.",
        ],
    ),
    code(
        521,
        "Web Server Is Down",
        "Cloudflare, not registered",
        Later,
        [
            "The origin server refused the connection of Cloudflare.",
            "The web server does not run, or a firewall blocks the addresses of Cloudflare.",
            "Start the web server, and permit the address ranges of Cloudflare.",
        ],
    ),
    code(
        522,
        "Connection Timed Out",
        "Cloudflare, not registered",
        Later,
        [
            "Cloudflare could not open a connection to the origin server in time.",
            "The server has too much load, or a firewall deletes the packets.",
            "Check the address in the DNS settings, the firewall, and the load of the server.",
        ],
    ),
    code(
        523,
        "Origin Is Unreachable",
        "Cloudflare, not registered",
        Later,
        [
            "Cloudflare has no route to the origin server.",
            "The address in the DNS settings is wrong or old.",
            "Correct the address of the server in the DNS settings.",
        ],
    ),
    code(
        524,
        "A Timeout Occurred",
        "Cloudflare, not registered",
        Idempotent,
        [
            "Cloudflare reached the origin server, but received no response in time.",
            "A request needs a long time, for example for a report.",
            "Work on the request in the background, and let the client ask for the result.",
        ],
    ),
    code(
        525,
        "SSL Handshake Failed",
        "Cloudflare, not registered",
        AfterChange,
        [
            "The TLS handshake between Cloudflare and the origin server failed.",
            "The server has no certificate, or supports no common cipher.",
            "Check the certificate and the TLS settings of the origin server.",
        ],
    ),
    code(
        526,
        "Invalid SSL Certificate",
        "Cloudflare, not registered",
        AfterChange,
        [
            "Cloudflare does not trust the certificate of the origin server.",
            "The certificate expired, is self-signed, or has another host name.",
            "Install a valid certificate on the origin server.",
        ],
    ),
    code(
        527,
        "Railgun Error",
        "Cloudflare, not registered",
        AfterChange,
        [
            "The connection to the Railgun program failed. Cloudflare ended the product.",
            "The origin server still uses Railgun.",
            "Remove Railgun from the origin server.",
        ],
    ),
    code(
        529,
        "Site Is Overloaded",
        "Some services, not registered",
        Later,
        [
            "The service has too much load.",
            "Many clients use the service at the same time.",
            "Wait longer after each attempt.",
        ],
    ),
    code(
        530,
        "Origin Error",
        "Cloudflare, not registered",
        AfterChange,
        [
            "Cloudflare cannot use the origin server. The body contains an error with the number 1xxx.",
            "The name of the origin server has no address in the DNS.",
            "Find the number in the body, and read its documentation.",
        ],
    ),
    code(
        561,
        "Unauthorized",
        "AWS load balancer, not registered",
        AfterChange,
        [
            "The identity provider returned an error during the login.",
            "The settings for OpenID Connect are wrong.",
            "Check the client identifier, its secret, and the addresses of the provider.",
        ],
    ),
    code(
        598,
        "Network Read Timeout Error",
        "Some proxies, not registered",
        Idempotent,
        [
            "A proxy waited too long for data from the server behind it.",
            "The server is slow, or the network lost the connection.",
            "Check the server and the time limit of the proxy.",
        ],
    ),
    code(
        599,
        "Network Connect Timeout Error",
        "Some proxies, not registered",
        Later,
        [
            "A proxy could not open a connection to the server behind it in time.",
            "The server does not run, or a firewall blocks the connection.",
            "Check the address, the port, and the firewall.",
        ],
    ),
];
