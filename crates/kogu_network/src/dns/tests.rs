use std::{
    io::{Read as _, Write as _},
    net::{TcpListener, UdpSocket},
    str::FromStr as _,
    thread,
    time::Instant,
};

use hickory_proto::{
    op::{Message, OpCode, ResponseCode},
    rr::{
        Name, RData, Record,
        rdata::{A, CNAME, MX, SOA, TXT},
    },
};
use kogu_tool::{Part, Table, Tone, testing};

use super::*;

fn name(text: &str) -> Name {
    Name::from_str(text).unwrap()
}

/// Starts a name server on UDP and on TCP, and returns its address. The function sets the
/// content of the answer.
fn serve(answer: impl Fn(&Name, RecordType, &mut Message) + Clone + Send + 'static) -> String {
    let (udp, tcp) = loop {
        let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
        // Another program can use the same number for UDP.
        if let Ok(udp) = UdpSocket::bind(tcp.local_addr().unwrap()) {
            break (udp, tcp);
        }
    };
    let address = udp.local_addr().unwrap().to_string();
    let respond = move |bytes: &[u8]| {
        let request = Message::from_vec(bytes).unwrap();
        let mut response = Message::response(request.metadata.id, OpCode::Query);
        response.metadata.recursion_desired = request.metadata.recursion_desired;
        response.metadata.recursion_available = true;
        let query = request.queries[0].clone();
        response.add_query(query.clone());
        answer(query.name(), query.query_type(), &mut response);
        response
    };
    let respond_tcp = respond.clone();
    thread::spawn(move || {
        let mut buffer = [0; 4096];
        while let Ok((length, peer)) = udp.recv_from(&mut buffer) {
            let response = respond(&buffer[..length]);
            let mut wrong = response.clone();
            wrong.metadata.id = wrong.metadata.id.wrapping_add(1);
            // The client must ignore a message for another question.
            udp.send_to(&wrong.to_vec().unwrap(), peer).unwrap();
            udp.send_to(b"abc", peer).unwrap();
            udp.send_to(&response.to_vec().unwrap(), peer).unwrap();
        }
    });
    thread::spawn(move || {
        while let Ok((mut stream, _)) = tcp.accept() {
            let mut length = [0; 2];
            stream.read_exact(&mut length).unwrap();
            let mut bytes = vec![0; usize::from(u16::from_be_bytes(length))];
            stream.read_exact(&mut bytes).unwrap();
            let mut response = respond_tcp(&bytes);
            response.metadata.truncation = false;
            let bytes = response.to_vec().unwrap();
            let length = u16::try_from(bytes.len()).unwrap().to_be_bytes();
            stream.write_all(&[&length, &bytes[..]].concat()).unwrap();
        }
    });
    address
}

fn look_up(source: &str, record: &'static str, server: &str) -> Result<Report, Problem> {
    let input = Input::new("")
        .with("source", source)
        .with_choice("record", record)
        .with_choice("resolver", "other")
        .with("server", server);
    testing::run(&Dns, input)
}

fn first_note(report: &Report) -> (Tone, &str) {
    let Some(Part::Note(note)) = report.parts.first() else {
        panic!("{report:?}");
    };
    (note.tone, &note.text)
}

fn table<'a>(report: &'a Report, title: &str) -> Option<&'a Table> {
    report.parts.iter().find_map(|part| match part {
        Part::Table(table) if table.title == title => Some(table),
        _ => None,
    })
}

fn rows<'a>(report: &'a Report, title: &str) -> Vec<Vec<&'a str>> {
    let table = table(report, title).unwrap_or_else(|| panic!("{title}: {report:?}"));
    let rows = table.rows.iter();
    rows.map(|row| row.iter().map(|cell| cell.text.as_str()).collect())
        .collect()
}

/// Answers for a name with an alias, and with some types.
fn example(asked: &Name, record: RecordType, message: &mut Message) {
    let host = name("host.example.net.");
    message.metadata.authentic_data = true;
    match record {
        RecordType::A => {
            message.add_answer(Record::from_rdata(
                asked.clone(),
                300,
                RData::CNAME(CNAME(host.clone())),
            ));
            let address = A::new(192, 0, 2, 7);
            message.add_answer(Record::from_rdata(host, 60, RData::A(address)));
        }
        RecordType::CNAME => {
            let alias = RData::CNAME(CNAME(host));
            message.add_answer(Record::from_rdata(asked.clone(), 300, alias));
        }
        RecordType::MX => {
            let mail = RData::MX(MX::new(10, name("mail.example.com.")));
            message.add_answer(Record::from_rdata(asked.clone(), 3600, mail));
        }
        _ => {}
    }
}

#[test]
fn all_types_have_a_table_without_repeated_records() {
    let server = serve(example);
    let report = look_up(" www.example.com ", "all", &server).unwrap();
    assert_eq!(
        first_note(&report),
        (Tone::Good, "www.example.com has 3 records.")
    );
    assert_eq!(
        rows(&report, "A"),
        [["host.example.net", "60", "192.0.2.7"]]
    );
    assert_eq!(
        rows(&report, "CNAME"),
        [["www.example.com", "300", "host.example.net"]]
    );
    assert_eq!(
        rows(&report, "MX"),
        [["www.example.com", "3,600", "10 mail.example.com"]]
    );
    assert_eq!(report.fact("Server"), Some(server.as_str()));
    assert_eq!(report.fact("Protocol"), Some("UDP"));
    assert_eq!(report.fact("DNSSEC"), Some("Confirmed"));
    assert!(report.fact("Time").is_some());
    let has_missing = |part: &Part| matches!(part, Part::Note(note) if note.text == "The name has no records of the types AAAA, TXT, NS, SOA, CAA, HTTPS.");
    assert!(report.parts.iter().any(has_missing), "{report:?}");
}

#[test]
fn a_missing_name_and_a_missing_record_are_different() {
    let soa = |message: &mut Message| {
        let rdata = SOA::new(
            name("ns.example.com."),
            name("admin.example.com."),
            1,
            2,
            3,
            4,
            900,
        );
        let record = Record::from_rdata(name("example.com."), 900, RData::SOA(rdata));
        message.add_authority(record);
    };
    let server = serve(move |_, _, message| {
        message.metadata.response_code = ResponseCode::NXDomain;
        soa(message);
    });
    let report = look_up("missing.example.com", "all", &server).unwrap();
    assert_eq!(
        first_note(&report),
        (
            Tone::Caution,
            "missing.example.com does not exist (NXDOMAIN)."
        )
    );
    assert_eq!(report.fact("Zone"), Some("example.com"));
    let server = serve(move |_, _, message| soa(message));
    let report = look_up("example.com", "AAAA", &server).unwrap();
    assert_eq!(
        first_note(&report),
        (
            Tone::Caution,
            "example.com exists, but it has no record of the type AAAA."
        )
    );
    assert_eq!(report.fact("DNSSEC"), Some("Not confirmed"));
}

#[test]
fn a_long_answer_comes_over_tcp() {
    let server = serve(|asked, _, message| {
        message.metadata.truncation = true;
        let text = TXT::try_new(
            ["a", "b"]
                .iter()
                .map(|letter| letter.repeat(250).into_bytes()),
        )
        .unwrap();
        message.add_answer(Record::from_rdata(asked.clone(), 1, RData::TXT(text)));
    });
    let report = look_up("example.com", "TXT", &server).unwrap();
    assert_eq!(report.fact("Protocol"), Some("TCP"));
    assert_eq!(rows(&report, "TXT")[0][2].len(), 500);
}

#[test]
fn an_address_has_a_name() {
    let server = serve(|asked, record, message| {
        assert_eq!(record, RecordType::PTR);
        // `dig -x` asks for both names.
        let is_known = [
            "7.2.0.192.in-addr.arpa.",
            "1.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.8.b.d.0.1.0.0.2.ip6.arpa.",
        ]
        .contains(&asked.to_ascii().as_str());
        assert!(is_known, "{asked}");
        let host = RData::PTR(hickory_proto::rr::rdata::PTR(name("host.example.net.")));
        message.add_answer(Record::from_rdata(asked.clone(), 1, host));
    });
    for (address, record) in [("192.0.2.7", "all"), ("2001:db8::1", "PTR")] {
        let report = look_up(address, record, &server).unwrap();
        assert_eq!(rows(&report, "PTR")[0][2], "host.example.net");
        assert!(first_note(&report).1.starts_with(address));
    }
}

#[test]
fn a_refusal_and_silence_are_problems() {
    let server = serve(|_, _, message| {
        message.metadata.response_code = ResponseCode::Refused;
    });
    let problem = look_up("example.com", "all", &server).unwrap_err();
    assert_eq!(
        problem.message,
        format!("{server} did not answer the question. It returned REFUSED.")
    );

    let silent = UdpSocket::bind("127.0.0.1:0").unwrap();
    let server = silent.local_addr().unwrap().to_string();
    let start = Instant::now();
    let problem = look_up("example.com", "A", &server).unwrap_err();
    assert!(
        problem
            .message
            .starts_with(&format!("{server} did not answer")),
        "{problem:?}"
    );
    assert!(start.elapsed() < query::LIMIT * 2);
}

#[test]
fn a_part_of_the_types_can_fail() {
    let server = serve(|asked, record, message| {
        if record == RecordType::CAA {
            message.metadata.response_code = ResponseCode::ServFail;
        } else {
            example(asked, record, message);
        }
    });
    let report = look_up("example.com", "all", &server).unwrap();
    let has_failure = |part: &Part| matches!(part, Part::Note(note) if note.tone == Tone::Caution && note.text.contains("CAA (SERVFAIL)"));
    assert!(report.parts.iter().any(has_failure), "{report:?}");
}

#[test]
fn a_name_with_a_record_exists() {
    // RFC 8020: the code applies to all types of a name, so the server is wrong.
    let server = serve(|asked, record, message| {
        if record == RecordType::AAAA {
            message.metadata.response_code = ResponseCode::NXDomain;
        } else {
            example(asked, record, message);
        }
    });
    let report = look_up("example.com", "all", &server).unwrap();
    let (tone, text) = first_note(&report);
    assert_eq!(tone, Tone::Good);
    assert!(text.starts_with("example.com has "), "{text}");
    let notes = |report: &Report| -> Vec<_> {
        let notes = report.parts.iter().filter_map(|part| match part {
            Part::Note(note) => Some((note.tone, note.text.clone())),
            _ => None,
        });
        notes.collect()
    };
    let expected = "The answers contradict each other. The server returned NXDOMAIN (no such name) for AAAA, but not for the other types.";
    assert!(
        notes(&report).contains(&(Tone::Caution, expected.to_owned())),
        "{report:?}"
    );
    let has_type = |(_, text): &(Tone, String)| {
        text.starts_with("The name has no records of the types ") && !text.contains("AAAA")
    };
    assert!(notes(&report).iter().any(has_type), "{report:?}");

    // RFC 6604: with an alias, the code applies to the target of the alias.
    let server = serve(|asked, record, message| {
        if record != RecordType::CNAME {
            message.metadata.response_code = ResponseCode::NXDomain;
        }
        let alias = RData::CNAME(CNAME(name("missing.example.net.")));
        message.add_answer(Record::from_rdata(asked.clone(), 300, alias));
    });
    let report = look_up("example.com", "all", &server).unwrap();
    assert_eq!(
        first_note(&report),
        (Tone::Good, "example.com has 1 record.")
    );
    let expected = "The name is an alias, and the target of the alias does not exist (NXDOMAIN).";
    assert_eq!(notes(&report)[1], (Tone::Caution, expected.to_owned()));
}

#[test]
fn a_wrong_name_or_server_has_a_place() {
    let problem = |source: &str, server: &str| look_up(source, "A", server).unwrap_err();
    for source in [
        "a b",
        "a..b",
        &"a".repeat(64),
        &format!("{}com", "abc.".repeat(80)),
    ] {
        assert_eq!(
            problem(source, "127.0.0.1:9").field,
            Some("source"),
            "{source}"
        );
    }
    assert_eq!(problem("example.com", "a b").field, Some("server"));
    assert_eq!(
        problem("example.com", "127.0.0.1:99999").field,
        Some("server")
    );
}

#[test]
fn a_name_can_have_several_forms() {
    let asked = |text: &str| Question::read(text).unwrap().name.to_ascii();
    assert_eq!(asked("Example.COM."), "example.com.");
    assert_eq!(
        asked("https://user@www.example.com:8443/a?b"),
        "www.example.com."
    );
    assert_eq!(asked("_dmarc.example.com"), "_dmarc.example.com.");
    // The Punycode is the output of the codec `idna` in Python.
    assert_eq!(asked("例え.example.com"), "xn--r8jz45g.example.com.");
    assert_eq!(asked("192.0.2.7"), "7.2.0.192.in-addr.arpa.");
    assert_eq!(asked("http://[2001:db8::1]/").len(), 73);
}
