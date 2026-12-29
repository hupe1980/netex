//! All limits on untrusted input.

/// Bytes of one document after inflating it. The largest document seen in a national delivery is 1.1 GB.
pub(crate) const DOCUMENT_BYTES: u64 = 4 << 30;
/// Bytes of one tag, text or comment.
pub(crate) const TOKEN_BYTES: u64 = 16 << 20;
/// Attributes of one tag. The root element with its namespaces has a dozen.
pub(crate) const ATTRIBUTES: usize = 256;
/// Open elements around one place. NeTEx in use stays below 40.
pub(crate) const DEPTH: usize = 256;
/// Files in one delivery, documents or not. Germany has 30 000.
pub(crate) const FILES: usize = or_in_tests(1_000_000, 100);
/// Objects of one document, and references in it that wait for their object. No real document gets there: at the
/// size of those in use, the limit on bytes comes first.
pub(crate) const ENTRIES: usize = or_in_tests(20_000_000, 1_000);
/// Objects remembered for the other documents, twelve bytes each. Germany has 20 million.
pub(crate) const REMEMBERED: usize = or_in_tests(200_000_000, 3_000);
/// Different objects named and not found in the same document. Switzerland has 440 000.
pub(crate) const OPEN_REFERENCES: usize = or_in_tests(5_000_000, 1_500);
/// Different trips between two stops, and positions of stops, that documents leave to be judged with others, and pairs
/// of stops with journeys that are too fast.
pub(crate) const TRIPS: usize = or_in_tests(10_000_000, 1_000);
/// Text of one object that is read, names and attributes included. The largest seen is 0.4 MB.
pub(crate) const OBJECT_BYTES: usize = 64 << 20;
/// Elements, attributes and texts of one object that is read, 24 bytes each.
pub(crate) const OBJECT_NODES: usize = or_in_tests(4_000_000, 1_000);
/// Bytes of what a calendar is made from, and of its sets of days, one for each week.
pub(crate) const CALENDAR_BYTES: usize = or_in_tests(4 << 30, 1 << 20);
/// Days of one period that are listed: more than a hundred years.
pub(crate) const PERIOD_DAYS: i64 = 40_000;
/// Bytes of objects read that wait for the caller, for each thread. Documents are read at once but given one after the
/// other, so this is how far a thread gets ahead.
pub(crate) const WAITING_BYTES: usize = or_in_tests(16 << 20, 256 << 10);
/// Findings kept for each rule.
pub(crate) const EXAMPLES: usize = 10_000;
/// Threads of one check or reader.
pub(crate) const THREADS: usize = 256;

/// Smaller limits in tests, so that they can be reached.
const fn or_in_tests(limit: usize, in_tests: usize) -> usize {
    if cfg!(test) { in_tests } else { limit }
}
