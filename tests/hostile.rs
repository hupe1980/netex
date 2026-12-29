//! Input made to harm: it is refused with a finding or an error, in bounded time and memory.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::io::Write;

use common::{Folder, archive, document};
use netex::{Error, Report, Rule};

fn check(content: impl AsRef<[u8]>) -> Report {
    let folder = Folder::with(&[("a.xml", content)]);
    netex::check(&folder.0).unwrap()
}

#[track_caller]
fn unreadable(content: impl AsRef<[u8]>, message: &str) {
    let report = check(content);
    assert!(!report.accepted);
    let finding = &report.rules[0].findings[0];
    assert_eq!(report.rules[0].rule, Rule::Unreadable, "{report}");
    assert!(finding.message.contains(message), "{:?} instead of {message:?}", finding.message);
    assert!(finding.place.line > 0, "where it breaks off: {finding:?}");
}

fn check_zip(content: impl AsRef<[u8]>) -> Result<Report, Error> {
    let folder = Folder::with(&[("delivery.zip", content)]);
    netex::check(folder.0.join("delivery.zip"))
}

#[test]
fn document_types_and_entities_are_refused() {
    let billion = "<!DOCTYPE x [<!ENTITY a \"aaaaaaaaaa\"><!ENTITY b \"&a;&a;&a;&a;&a;\">]>".to_owned()
        + &document("<Name>&b;</Name>");
    unreadable(billion, "document type");
    unreadable("<!DOCTYPE x SYSTEM \"file:///etc/passwd\">".to_owned() + &document(""), "document type");
    unreadable(document("<Line id=\"&b;\"/>"), "`b`");
    unreadable(document("<Name>&b;</Name>"), "&b;");
}

#[test]
fn depth_is_limited() {
    let nested = |depth: usize| document(&("<a id='a'>".repeat(depth) + &"</a>".repeat(depth)));
    assert!(check(nested(200)).accepted);
    unreadable(nested(300), "256");
    unreadable(document(&"<a>".repeat(1_000_000)), "256");
}

#[test]
fn a_piece_without_an_end_is_not_gathered_for_ever() {
    for piece in ["<Name>", "<!--", "<Line id=\"", "<![CDATA["] {
        let content = document("").replace("</PublicationDelivery>", piece) + &"x".repeat(17 << 20);
        unreadable(content, "16 MiB");
    }
}

#[test]
fn broken_xml_is_a_finding() {
    for content in
        ["", " ", "hello", "<", "<a", "<?xml", "\0\0\0", "<PublicationDelivery", "</a>", "\u{feff}"]
    {
        assert!(!check(content).accepted, "{content:?}");
    }
    unreadable(document("<a></b>"), "`</b>`");
    unreadable(document("</a>"), "`</a>`");
    unreadable(document("<Line id=x/>"), "value");
    unreadable(document("<Line id='x' id='y'/>"), "the attribute id is stated twice");
    let many: String = (0..20).map(|n| format!(" a{n}='x'")).collect();
    assert!(check(document(&format!("<Line id='x'{many}/>"))).accepted);
    unreadable(document(&format!("<Line id='x'{many} a3='y'/>")), "duplicated attribute");
    let many: String = (0..300).map(|n| format!(" a{n}='x'")).collect();
    unreadable(document(&format!("<Line{many}/>")), "more than 256 attributes");
    unreadable(document("<Line id='<'/>"), "`&lt;`");
    unreadable(document("<Name>\u{1}</Name>"), "control character");
    unreadable(document("<Name>&#1;</Name>"), "control character");
    unreadable(document("<Line id='&#1;'/>"), "control character");
    unreadable(document("<1Line/>"), "<1Line> is not a name");
    unreadable(document("") + "<PublicationDelivery/>", "second");
    unreadable(
        b"<PublicationDelivery xmlns='http://www.netex.org.uk/netex'><Line id='\xFF'/></PublicationDelivery>",
        "UTF-8",
    );
    let utf16: Vec<u8> = "\u{feff}<PublicationDelivery/>".encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert!(!check(utf16).accepted);
}

#[test]
fn numbers_out_of_range_do_no_harm() {
    let huge = "9".repeat(400);
    let report = check(document(&format!(
        "<Location><Longitude>{huge}</Longitude><Latitude>1e999</Latitude></Location>\
         <X><FromDate>{huge}-01-01</FromDate><ToDate>-{huge}</ToDate><ValidDayBits>1</ValidDayBits></X>\
         <X><FromDate>0000-00-00</FromDate><ToDate>9999-12-31T99:99:99+99:99</ToDate><ValidDayBits>1</ValidDayBits></X>\
         <calls><Call order='{huge}'><Arrival><Time>99:99:99</Time><DayOffset>{huge}</DayOffset></Arrival></Call></calls>"
    )));
    let found: Vec<_> = report.rules.iter().map(|rule| (rule.rule, rule.count)).collect();
    assert_eq!(found, [(Rule::ValueInvalid, 8)], "{report}");
}

#[test]
fn what_controls_a_terminal_is_shown_not_obeyed() {
    // XML has no escape character, but the control sequence introducer of eight bits.
    let content = document("<Line id='l'/><LineRef ref='\u{9b}2J\u{202E}' version='1'/>");
    let report = check_zip(archive(&[("a\nAccepted\r\u{1b}[2J.xml", content)])).unwrap();
    let (text, json) = (report.to_string(), report.to_json());
    for output in [&text, &json] {
        assert!(!output.contains(['\u{1b}', '\u{9b}', '\u{202E}']), "{output:?}");
    }
    assert!(text.contains("\\u{9b}2J\\u{202e}"), "{text}");
    assert!(text.contains("  a\\u{a}Accepted\\u{d}\\u{1b}[2J.xml:"), "{text}");
    assert!(json.contains("\\u001b[2J") && json.contains("\\u009b2J\\u202e"));
    // Names of elements are counted, and are as free as any other text.
    let references: String =
        (0..6).map(|n| format!("<X\u{202E}Ref ref='{n}' version='1'/><Y\u{9b}Ref ref='{n}'/>")).collect();
    let text = check(document(&references)).to_string();
    assert!(!text.contains(['\u{9b}', '\u{202E}']), "{text:?}");
}

#[test]
fn an_archive_is_what_it_says() {
    assert!(matches!(check_zip("no archive"), Err(Error::Archive { .. })));
    assert!(matches!(check_zip(""), Err(Error::Archive { .. })));
    let whole = archive(&[("a.xml", document("<Line id='x'/>"))]);
    assert!(check_zip(&whole).unwrap().accepted);
    for end in [10, whole.len() / 2, whole.len() - 1] {
        assert!(check_zip(&whole[..end]).is_err());
    }
    // A flipped byte in the data: the sum over the content does not fit.
    let mut flipped = whole.clone();
    flipped[60] ^= 1;
    let report = check_zip(&flipped);
    assert!(!report.is_ok_and(|report| report.accepted));
}

#[test]
fn two_members_of_one_name_are_refused() {
    let one = archive(&[("a.xml", document("")), ("b.xml", document(""))]);
    let text = one.iter().map(|byte| *byte as char).collect::<String>().replace("b.xml", "a.xml");
    let same: Vec<u8> = text.chars().map(|character| character as u8).collect();
    let error = check_zip(same).unwrap_err();
    assert!(error.to_string().contains("the same name"), "{error}");
}

#[test]
fn a_bomb_is_read_in_bounded_memory_and_ends_with_a_finding() {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("a.xml", zip::write::SimpleFileOptions::default()).unwrap();
    zip.write_all(document("").replace("</PublicationDelivery>", "<Name>").as_bytes()).unwrap();
    let piece = vec![b'x'; 1 << 20];
    for _ in 0..200 {
        zip.write_all(&piece).unwrap();
    }
    let bomb = zip.finish().unwrap().into_inner();
    assert!(bomb.len() < 1 << 20);
    let report = check_zip(bomb).unwrap();
    assert_eq!(report.rules[0].rule, Rule::Unreadable);
    assert!(report.bytes < 20 << 20, "it stopped at the limit, not at the end");
}

#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    let folder = Folder::with(&[("a.xml", document("<Line id='x'/>"))]);
    let outside = Folder::with(&[("secret.xml", document("<a>"))]);
    std::os::unix::fs::symlink(outside.0.join("secret.xml"), folder.0.join("b.xml")).unwrap();
    std::os::unix::fs::symlink(&outside.0, folder.0.join("more")).unwrap();
    std::os::unix::fs::symlink(&folder.0, folder.0.join("circle")).unwrap();
    let report = netex::check(&folder.0).unwrap();
    assert!(report.accepted, "{report}");
    assert_eq!(
        (report.documents, report.left_out),
        (1, vec!["b.xml".into(), "circle".into(), "more".into()])
    );
}

#[test]
fn many_findings_are_counted_and_few_are_kept() {
    let references: String = (0..200_000).map(|n| format!("<LineRef ref='{n}' version='1'/>")).collect();
    let report = check(document(&references));
    assert_eq!((report.rules[0].count, report.rules[0].findings.len()), (200_000, 5));
    assert!(matches!(netex::Check::new().examples(10_001).run("."), Err(Error::Limit { limit: 10_000, .. })));
}

#[test]
fn an_element_may_have_any_name() {
    let references: String = (0..20_000).map(|n| format!("<R{n}Ref ref='{n}' version='1'/>")).collect();
    let long = format!("<{}Ref ref='x' version='1'/>", "x".repeat(1_000));
    let report = check(document(&(references + &long)));
    let elements = &report.rules[0].elements;
    assert_eq!((elements.len(), &elements[0]), (10_001, &("others".into(), 10_001)), "no more are kept");
}

#[test]
fn objects_of_one_name_do_not_slow_the_check() {
    let timed = |content: String| {
        let started = std::time::Instant::now();
        (check(content), started.elapsed())
    };
    let distinct: String = (0..300_000).map(|n| format!("<Line id='{n}' version='1'/>")).collect();
    let (_, usual) = timed(document(&distinct));
    let (report, same) = timed(document(&"<Line id='a' version='1'/>".repeat(300_000)));
    assert_eq!((report.rules[0].rule, report.rules[0].count), (Rule::IdDuplicate, 299_999));
    // Compared one by one, it would be thousands of times.
    assert!(same < usual * 20, "{same:?}, {usual:?} with different names");
}
