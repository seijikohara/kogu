//! The exchange with a name server.

use std::{
    io,
    net::{Ipv4Addr, Ipv6Addr, SocketAddr},
    time::Duration,
};

use hickory_proto::{
    op::{Edns, Message, MessageType, Query},
    rr::{Name, RecordType},
};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpStream, UdpSocket},
    time::{Instant, timeout, timeout_at},
};

/// The time limit for all questions.
pub const LIMIT: Duration = Duration::from_secs(10);
/// The time for one attempt. A lost message of UDP needs a second attempt.
const ATTEMPT: Duration = Duration::from_secs(2);
/// The number of attempts for each server.
const ATTEMPTS: usize = 2;
/// The longest message of UDP, in bytes. DNS Flag Day 2020 recommends the value, because a
/// longer message can become lost.
const PAYLOAD: u16 = 1232;

/// The way of an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    /// One message in each direction.
    Udp,
    /// A connection, for a long answer.
    Tcp,
}

/// The answer of a name server.
#[derive(Clone, Debug)]
pub struct Answer {
    /// The type of the question.
    pub record: RecordType,
    /// The server that answered.
    pub server: SocketAddr,
    /// The way of the answer.
    pub protocol: Protocol,
    /// The time from the question to the answer.
    pub time: Duration,
    /// The complete message.
    pub message: Message,
}

/// Asks the servers one after the other until one of them answers. Returns the last error
/// if no server answers.
pub async fn ask(servers: &[SocketAddr], name: &Name, record: RecordType) -> io::Result<Answer> {
    let end = Instant::now() + LIMIT;
    let mut last = io::Error::from(io::ErrorKind::TimedOut);
    for server in servers {
        for _ in 0..ATTEMPTS {
            let attempt = timeout(ATTEMPT, ask_once(*server, name, record));
            match timeout_at(end, attempt).await {
                Ok(Ok(Ok(answer))) => return Ok(answer),
                Ok(Ok(Err(error))) => {
                    last = error;
                    // The same error comes again at once, for example without a route.
                    break;
                }
                Ok(Err(_)) => {}
                Err(_) => return Err(last),
            }
        }
    }
    Err(last)
}

async fn ask_once(server: SocketAddr, name: &Name, record: RecordType) -> io::Result<Answer> {
    let start = Instant::now();
    let question = question(name, record);
    let bytes = question.to_vec().map_err(io::Error::other)?;
    let mut protocol = Protocol::Udp;
    let mut message = ask_udp(server, &question, &bytes).await?;
    if message.metadata.truncation {
        protocol = Protocol::Tcp;
        message = ask_tcp(server, &question, &bytes).await?;
    }
    Ok(Answer {
        record,
        server,
        protocol,
        time: start.elapsed(),
        message,
    })
}

fn question(name: &Name, record: RecordType) -> Message {
    let mut message = Message::query();
    message.add_query(Query::query(name.clone(), record));
    message.metadata.recursion_desired = true;
    // RFC 6840 lets the server report its check of DNSSEC without the signatures.
    message.metadata.authentic_data = true;
    let mut edns = Edns::new();
    edns.set_max_payload(PAYLOAD);
    message.set_edns(edns);
    message
}

async fn ask_udp(server: SocketAddr, question: &Message, bytes: &[u8]) -> io::Result<Message> {
    let any: SocketAddr = if server.is_ipv4() {
        (Ipv4Addr::UNSPECIFIED, 0).into()
    } else {
        (Ipv6Addr::UNSPECIFIED, 0).into()
    };
    let socket = UdpSocket::bind(any).await?;
    // A connected socket receives only messages of the server.
    socket.connect(server).await?;
    socket.send(bytes).await?;
    let mut buffer = vec![0; usize::from(PAYLOAD)];
    loop {
        let length = socket.recv(&mut buffer).await?;
        // Somebody else can guess the port, so a wrong message does not end the wait.
        if let Some(message) = read(&buffer[..length], question) {
            return Ok(message);
        }
    }
}

async fn ask_tcp(server: SocketAddr, question: &Message, bytes: &[u8]) -> io::Result<Message> {
    let mut stream = TcpStream::connect(server).await?;
    let length = u16::try_from(bytes.len()).map_err(io::Error::other)?;
    let mut request = length.to_be_bytes().to_vec();
    request.extend_from_slice(bytes);
    stream.write_all(&request).await?;
    let length = stream.read_u16().await?;
    let mut answer = vec![0; usize::from(length)];
    stream.read_exact(&mut answer).await?;
    read(&answer, question).ok_or_else(|| io::ErrorKind::InvalidData.into())
}

/// Reads a message, and checks whether it belongs to the question.
fn read(bytes: &[u8], question: &Message) -> Option<Message> {
    let message = Message::from_vec(bytes).ok()?;
    let is_answer = message.metadata.message_type == MessageType::Response
        && message.metadata.id == question.metadata.id;
    // A server can omit the question if it cannot read it.
    let is_same = match (message.queries.first(), question.queries.first()) {
        (Some(found), Some(asked)) => {
            found.name() == asked.name() && found.query_type() == asked.query_type()
        }
        _ => true,
    };
    (is_answer && is_same).then_some(message)
}
