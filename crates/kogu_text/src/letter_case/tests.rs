use kogu_tool::{Part, testing::run};

use super::*;

fn changed(text: &str, form: &'static str) -> String {
    let input = Input::new("")
        .with("source", text)
        .with_choice("form", form);
    run(&LetterCase, input).unwrap().first_text().to_owned()
}

#[test]
fn a_name_has_words() {
    let cases: [(&str, &[&str]); 16] = [
        ("HTTPServer", &["HTTP", "Server"]),
        ("userID2", &["user", "ID2"]),
        ("parseHTTPResponse", &["parse", "HTTP", "Response"]),
        ("user2Name", &["user2", "Name"]),
        ("sha256sum", &["sha256sum"]),
        ("userIDs", &["user", "IDs"]),
        ("URLsOfPages", &["URLs", "Of", "Pages"]),
        ("HTTPserver", &["HTT", "Pserver"]),
        ("__a--b..c/d e__", &["a", "b", "c", "d", "e"]),
        ("don't stop", &["dont", "stop"]),
        ("ÉcoleÜber", &["École", "Über"]),
        ("e\u{301}tE\u{301}t", &["e\u{301}t", "E\u{301}t"]),
        ("ДомКнига", &["Дом", "Книга"]),
        ("東京Tower", &["東京", "Tower"]),
        ("ｕｓｅｒＮａｍｅ", &["ｕｓｅｒ", "Ｎａｍｅ"]),
        (" - ", &[]),
    ];
    for (text, expected) in cases {
        assert_eq!(words::split(text), expected, "{text}");
    }
}

#[test]
fn all_forms_of_a_name() {
    let input = Input::new("").with("source", "parseHTTPResponse2");
    let report = run(&LetterCase, input).unwrap();
    let [Part::Facts(facts)] = &report.parts[..] else {
        panic!("{report:?}");
    };
    let facts: Vec<_> = facts
        .facts
        .iter()
        .map(|fact| (fact.name.as_str(), fact.value.as_str()))
        .collect();
    let expected = [
        ("camelCase", "parseHttpResponse2"),
        ("PascalCase", "ParseHttpResponse2"),
        ("snake_case", "parse_http_response2"),
        ("CONSTANT_CASE", "PARSE_HTTP_RESPONSE2"),
        ("kebab-case", "parse-http-response2"),
        ("Train-Case", "Parse-Http-Response2"),
        ("dot.case", "parse.http.response2"),
        ("path/case", "parse/http/response2"),
        ("Title Case", "Parse HTTP Response2"),
        ("Sentence case", "Parse HTTP response2"),
        ("UPPERCASE", "PARSEHTTPRESPONSE2"),
        ("lowercase", "parsehttpresponse2"),
    ];
    assert_eq!(facts, expected);
}

#[test]
fn several_lines_have_a_table() {
    let input = Input::new("").with("source", "userName\r\n\r\n 会社名 \r\n");
    let report = run(&LetterCase, input).unwrap();
    let [Part::Table(table)] = &report.parts[..] else {
        panic!("{report:?}");
    };
    assert_eq!(table.columns.len(), FORMS.len());
    assert_eq!(table.rows.len(), 2);
    assert_eq!(table.rows[0][3].text, "user_name");
    assert_eq!(table.rows[1][0].text, "会社名");
    let input = Input::new("").with("source", " \n");
    assert!(matches!(
        run(&LetterCase, input).unwrap().parts[..],
        [Part::Note(_)]
    ));
}

#[test]
fn a_form_keeps_the_lines_and_the_spaces_around_them() {
    assert_eq!(
        changed("  userName,\r\n\tuserId\n\nlast", "snake"),
        "  user_name\r\n\tuser_id\n\nlast"
    );
    assert_eq!(changed("straße ΟΔΟΣ", "upper"), "STRASSE ΟΔΟΣ");
    assert_eq!(changed("ΟΔΟΣ", "lower"), "οδος");
    assert_eq!(changed("ßa b", "pascal"), "SsaB");
}

#[test]
fn a_text_keeps_its_signs_in_title_and_sentence_case() {
    let cases = [
        ("the \"quick\" fox's den", "The \"Quick\" Fox's Den"),
        ("READ THE NASA PAGE", "Read The Nasa Page"),
        ("read the NASA page", "Read The NASA Page"),
        ("user_name", "User Name"),
        ("e.g. (one) a/b", "E.g. (One) A/b"),
    ];
    for (text, expected) in cases {
        assert_eq!(changed(text, "title"), expected);
    }
    let cases = [
        (
            "Hello World. this Is NASA, and I am Here! \"Yes.\" no",
            "Hello world. This is NASA, and I am here! \"Yes.\" No",
        ),
        ("HELLO WORLD", "Hello world"),
        ("userName", "User name"),
        ("- one Two", "- One two"),
        ("これは Test です。 next", "これは test です。 Next"),
    ];
    for (text, expected) in cases {
        assert_eq!(changed(text, "sentence"), expected);
    }
}

/// The expected texts are the output of `unicodedata.normalize("NFKC", …)` in Python 3
/// for the other direction.
#[test]
fn letters_have_two_widths() {
    let full = "ガギグパヴヷアイウ「」、。・ー";
    let half = "ｶﾞｷﾞｸﾞﾊﾟｳﾞﾜﾞｱｲｳ｢｣､｡･ｰ";
    assert_eq!(changed(half, "full"), full);
    assert_eq!(changed(full, "half"), half);
    assert_eq!(changed("Ａｂ１！　￥～漢字がヰ", "half"), "Ab1! ¥~漢字がヰ");
    assert_eq!(changed("Ab1! ¥~", "full"), "Ａｂ１！　￥～");
    assert_eq!(changed("ｱﾞﾟﾞ", "full"), "ア゛゜゛");
    assert_eq!(changed("か\u{3099}カ\u{3099}", "half"), "か\u{3099}ｶﾞ");
}

#[test]
fn kana_have_two_syllabaries() {
    assert_eq!(
        changed("カタカナ ｶﾞ ヴヵヽ ABC", "hiragana"),
        "かたかな が ゔゕゝ ABC"
    );
    assert_eq!(
        changed("ひらがな ゔゕゝー 漢字", "katakana"),
        "ヒラガナ ヴヵヽー 漢字"
    );
}

#[test]
fn a_byte_order_mark_is_no_letter() {
    assert_eq!(changed("\u{feff}userName\n", "kebab"), "user-name\n");
    assert_eq!(changed("\u{feff}user name", "title"), "User Name");
    let input = Input::new("").with("source", "\u{feff}userName");
    let report = run(&LetterCase, input).unwrap();
    assert_eq!(report.fact("camelCase"), Some("userName"));
    let Some(Part::Note(note)) = report.parts.first() else {
        panic!("{report:?}");
    };
    let expected = "The text starts with a byte order mark. The result does not contain the mark.";
    assert_eq!(note.text, expected);
}
