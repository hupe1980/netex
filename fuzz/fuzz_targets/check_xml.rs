//! Any bytes as a document.
#![no_main]

mod shared;

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    // Below the root element, where the rules are, unless the bytes bring their own.
    if data.starts_with(b"<P") || data.starts_with(b"<?") {
        shared::check("a.xml", data);
    } else {
        let mut document = b"<PublicationDelivery xmlns=\"http://www.netex.org.uk/netex\">".to_vec();
        document.extend_from_slice(data);
        document.extend_from_slice(b"</PublicationDelivery>");
        shared::check("a.xml", &document);
    }
});
