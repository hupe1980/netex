//! The check of a delivery.

use std::{
    cmp::Reverse,
    collections::HashMap,
    fmt,
    hash::RandomState,
    io,
    ops::ControlFlow,
    path::Path,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

use crate::{
    Error, Finding, Report, Rule, RuleReport, Severity, limits,
    locate::{Found, locate},
    refs::{Hash, How, Known, Map, Target},
    scan::Scanner,
    source::Source,
    speed::{Pairs, Stops, Trips, add_pair, extend, judge},
    text::number,
    xml::shorten,
};

/// How many threads to start for as many jobs; 0 is as many as there are cores.
pub(crate) fn threads(asked: usize, jobs: usize) -> usize {
    let threads = if asked == 0 { thread::available_parallelism().map_or(1, usize::from) } else { asked };
    threads.min(jobs).min(limits::THREADS)
}

/// The progress of a check.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Progress {
    /// Documents read so far.
    pub documents: u64,
    /// Documents in the delivery.
    pub of: u64,
}

type OnProgress<'a> = Box<dyn FnMut(Progress) -> ControlFlow<()> + 'a>;

/// A configurable check.
///
/// ```no_run
/// use netex::{Check, Rule};
///
/// let report = Check::new().allow(Rule::IdDuplicate).deny(Rule::RefOutside).examples(20).run("delivery.zip")?;
/// println!("{report}");
/// # Ok::<(), netex::Error>(())
/// ```
#[must_use = "a check does nothing until it runs"]
pub struct Check<'a> {
    rules: [Setting; Rule::ALL.len()],
    examples: usize,
    threads: usize,
    on_progress: Option<OnProgress<'a>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Setting {
    Default,
    Allow,
    AllowUpTo(u64),
    Deny,
}

impl Default for Check<'_> {
    fn default() -> Self {
        Self { rules: [Setting::Default; Rule::ALL.len()], examples: 5, threads: 0, on_progress: None }
    }
}

impl fmt::Debug for Check<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Check")
            .field("examples", &self.examples)
            .field("threads", &self.threads)
            .finish_non_exhaustive()
    }
}

impl<'a> Check<'a> {
    /// A check with every rule at its default severity.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reports the rule but accepts its findings. [`Rule::Unreadable`] cannot be allowed.
    pub fn allow(self, rule: Rule) -> Self {
        self.set(rule, Setting::Allow)
    }

    /// Accepts up to so many findings of the rule. If there are more, it counts as an error, whatever its severity.
    ///
    /// With the number of known problems, a check fails only when new ones appear. [`Rule::Unreadable`] cannot be
    /// allowed.
    pub fn allow_up_to(self, rule: Rule, count: u64) -> Self {
        self.set(rule, Setting::AllowUpTo(count))
    }

    /// Treats the rule as an error.
    pub fn deny(self, rule: Rule) -> Self {
        self.set(rule, Setting::Deny)
    }

    fn set(mut self, rule: Rule, setting: Setting) -> Self {
        if let Some(of_rule) = self.rules.get_mut(rule.index()) {
            *of_rule = setting;
        }
        self
    }

    /// How many findings to report per rule: 5 by default, 10,000 at most. All are counted.
    pub fn examples(mut self, per_rule: usize) -> Self {
        self.examples = per_rule;
        self
    }

    /// How many threads to use. 0, the default, means one per core.
    pub fn threads(mut self, threads: usize) -> Self {
        self.threads = threads;
        self
    }

    /// Calls a function on this thread, about ten times a second. If it returns `Break`, the check ends with
    /// [`Error::Stopped`].
    ///
    /// ```no_run
    /// use std::{ops::ControlFlow, time::{Duration, Instant}};
    ///
    /// let end = Instant::now() + Duration::from_secs(60);
    /// let report = netex::Check::new()
    ///     .on_progress(|progress| {
    ///         eprintln!("{} of {} documents", progress.documents, progress.of);
    ///         if Instant::now() < end { ControlFlow::Continue(()) } else { ControlFlow::Break(()) }
    ///     })
    ///     .run("delivery.zip")?;
    /// # Ok::<(), netex::Error>(())
    /// ```
    pub fn on_progress(mut self, function: impl FnMut(Progress) -> ControlFlow<()> + 'a) -> Self {
        self.on_progress = Some(Box::new(function));
        self
    }

    /// Checks an XML document, a folder including subfolders, or a zip archive.
    ///
    /// # Errors
    ///
    /// When there is no verdict: the delivery cannot be opened, holds nothing to check, is beyond a limit, or the check
    /// was stopped.
    pub fn run(mut self, path: impl AsRef<Path>) -> Result<Report, Error> {
        if let Some(Setting::Allow | Setting::AllowUpTo(_)) = self.rules.get(Rule::Unreadable.index()) {
            return Err(Error::NotAllowable(Rule::Unreadable));
        }
        if self.examples > limits::EXAMPLES {
            return Err(Error::Limit { what: "examples for each rule", limit: limits::EXAMPLES });
        }
        let source = Source::open(path.as_ref())?;
        let mut gathered = self.read(&source)?;
        gathered.settle();
        let mut report = Report {
            documents: gathered.documents,
            bytes: gathered.bytes,
            objects: gathered.objects,
            references: gathered.references,
            unchecked_references: gathered.unchecked,
            ..Report::default()
        };
        report.rules = self.look_up(&source, gathered)?;
        if report.rules.is_empty() && report.objects == 0 {
            return Err(Error::Empty { path: path.as_ref().to_owned() });
        }
        report.accepted = report.rules.iter().all(|rule| rule.allowed || rule.severity != Severity::Error);
        report.left_out = source.left_out;
        Ok(report)
    }

    /// Reads every document once.
    fn read(&mut self, source: &Source) -> Result<Gathered, Error> {
        let documents = &source.documents;
        // Large ones first, so that none is left over when the others are done.
        let mut order: Vec<usize> = (0..documents.len()).collect();
        order.sort_by_key(|index| Reverse(documents.get(*index).map_or(0, |document| document.size)));
        let hash = Hash::new(RandomState::new());
        let gathered = Mutex::new(Gathered::new(self.examples));
        let examples = self.examples;
        self.work(source, order.len(), |work| {
            let mut scanner = Scanner::new(hash.clone(), examples);
            let mut known = Known::default();
            let mut reader = source.reader()?;
            while let Some((index, document)) = work
                .next()
                .and_then(|next| order.get(next))
                .and_then(|index| Some((*index, documents.get(*index)?)))
            {
                let facts = match reader.open(document) {
                    Ok(input) => scanner.scan(input, work.stop, &mut known),
                    Err(error) => scanner.scan(Broken(error), work.stop, &mut known),
                };
                let Some(facts) = facts else { return Ok(()) };
                lock(&gathered).add(index, facts)?;
                work.done.fetch_add(1, Ordering::Relaxed);
            }
            known.close();
            lock(&gathered).known.push(known);
            Ok(())
        })?;
        Ok(gathered.into_inner().unwrap_or_else(PoisonError::into_inner))
    }

    /// Reads the documents of the findings to show again, to say where they are.
    fn look_up(&mut self, source: &Source, gathered: Gathered) -> Result<Vec<RuleReport>, Error> {
        let mut wanted: Vec<(usize, u64)> = gathered
            .rules
            .iter()
            .flat_map(|rule| &rule.shown)
            .flat_map(|shown| {
                std::iter::once((shown.document, shown.at)).chain(shown.stops.into_iter().flatten())
            })
            .collect();
        wanted.sort_unstable();
        wanted.dedup();
        let groups: Vec<&[(usize, u64)]> = wanted.chunk_by(|a, b| a.0 == b.0).collect();
        let found: Vec<Mutex<Vec<Found>>> = groups.iter().map(|_| Mutex::new(Vec::new())).collect();
        self.work(source, groups.len(), |work| {
            let mut reader = source.reader()?;
            while let Some((group, found)) =
                work.next().and_then(|next| Some((groups.get(next)?, found.get(next)?)))
            {
                let Some(document) = group.first().and_then(|(index, _)| source.documents.get(*index)) else {
                    continue;
                };
                let positions: Vec<u64> = group.iter().map(|(_, at)| *at).collect();
                *lock(found) = match reader.open(document) {
                    Ok(input) => locate(input, &document.name, &positions, work.stop),
                    Err(error) => locate(Broken(error), &document.name, &positions, work.stop),
                };
            }
            Ok(())
        })?;
        let found: Vec<Found> = found
            .into_iter()
            .flat_map(|found| found.into_inner().unwrap_or_else(PoisonError::into_inner))
            .collect();

        let found = |document, at| found.get(wanted.binary_search(&(document, at)).ok()?);
        let mut rules = Vec::new();
        for (rule, of_rule) in Rule::ALL.iter().copied().zip(gathered.rules) {
            if of_rule.count == 0 {
                continue;
            }
            let setting = self.rules.get(rule.index()).copied().unwrap_or(Setting::Default);
            let (allowed, severity) = match setting {
                Setting::Default => (false, rule.severity()),
                Setting::Allow => (true, rule.severity()),
                Setting::AllowUpTo(most) if of_rule.count <= most => (true, rule.severity()),
                Setting::AllowUpTo(_) | Setting::Deny => (false, Severity::Error),
            };
            let findings = of_rule.shown.into_iter().filter_map(|shown| {
                let here = found(shown.document, shown.at)?;
                let mut place = here.place.clone();
                if let Some(document) = source.documents.get(shown.document) {
                    place.document.clone_from(&document.name);
                }
                let mut text = message(rule, shown.message, here);
                if let Some([a, b]) = shown.stops {
                    let name = |(document, at)| {
                        found(document, at).and_then(|found| found.place.object.clone()).unwrap_or_default()
                    };
                    text = format!("{text} between {} and {}", name(a), name(b));
                }
                Some(Finding { message: text, occurrences: shown.occurrences, place })
            });
            let mut elements: Vec<_> =
                of_rule.elements.into_iter().map(|(name, count)| (name.to_string(), count)).collect();
            elements.sort_unstable_by(|a, b| (Reverse(a.1), &a.0).cmp(&(Reverse(b.1), &b.0)));
            rules.push(RuleReport {
                rule,
                severity,
                allowed,
                allowed_up_to: if let Setting::AllowUpTo(most) = setting { Some(most) } else { None },
                count: of_rule.count,
                occurrences: of_rule.occurrences,
                elements,
                findings: findings.collect(),
            });
        }
        rules.sort_by_key(|rule| (Reverse(rule.severity), rule.allowed, rule.rule));
        Ok(rules)
    }

    /// Runs `job` on several threads while this one reports the progress.
    fn work(
        &mut self,
        source: &Source,
        jobs: usize,
        job: impl Fn(&Work<'_>) -> Result<(), Error> + Sync,
    ) -> Result<(), Error> {
        let threads = threads(self.threads, jobs);
        let stop = AtomicBool::new(false);
        let (next, done) = (AtomicUsize::new(0), AtomicU64::new(0));
        let error = Mutex::new(None);
        let caller = thread::current();
        thread::scope(|scope| {
            let running: Vec<_> = (0..threads)
                .map(|_| {
                    scope.spawn(|| {
                        if let Err(failed) = job(&Work { next: &next, done: &done, stop: &stop, jobs }) {
                            stop.store(true, Ordering::Relaxed);
                            lock(&error).get_or_insert(failed);
                        }
                        caller.unpark();
                    })
                })
                .collect();
            while running.iter().any(|thread| !thread.is_finished()) {
                thread::park_timeout(Duration::from_millis(100));
                if let Some(on_progress) = &mut self.on_progress {
                    let of = source.documents.len() as u64;
                    let progress = Progress { documents: done.load(Ordering::Relaxed).min(of), of };
                    if on_progress(progress).is_break() {
                        stop.store(true, Ordering::Relaxed);
                        lock(&error).get_or_insert(Error::Stopped);
                    }
                }
            }
            for thread in running {
                if thread.join().is_err() {
                    lock(&error).get_or_insert(Error::Failed);
                }
            }
        });
        error.into_inner().unwrap_or_else(PoisonError::into_inner).map_or(Ok(()), Err)
    }
}

/// The share of one thread.
struct Work<'a> {
    next: &'a AtomicUsize,
    done: &'a AtomicU64,
    stop: &'a AtomicBool,
    jobs: usize,
}

impl Work<'_> {
    fn next(&self) -> Option<usize> {
        let next = self.next.fetch_add(1, Ordering::Relaxed);
        (next < self.jobs && !self.stop.load(Ordering::Relaxed)).then_some(next)
    }
}

/// A document that cannot even be opened: reading it gives the reason, as with one that breaks off.
struct Broken(io::Error);

impl io::Read for Broken {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::new(self.0.kind(), self.0.to_string()))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A finding before its place is looked up.
struct Shown {
    occurrences: u64,
    document: usize,
    at: u64,
    message: String,
    /// Where the two stops are that it is about.
    stops: Option<[(usize, u64); 2]>,
}

/// The findings of one rule: all counted, the first ones kept.
#[derive(Default)]
struct OfRule {
    count: u64,
    occurrences: u64,
    shown: Vec<Shown>,
    /// How many are about elements of each name.
    elements: HashMap<Arc<str>, u64>,
}

impl OfRule {
    /// Keeps a finding for as long as it is among the first `most`.
    fn show(&mut self, shown: Shown, most: usize) {
        self.shown.push(shown);
        if self.shown.len() >= most.saturating_mul(2) + 64 {
            self.cut(most);
        }
    }

    /// The most frequent first, then in the order of the delivery. No two findings are equal in this order, so that it
    /// does not matter which thread found them.
    fn cut(&mut self, most: usize) {
        self.shown.sort_unstable_by(|a, b| {
            let order = |shown: &Shown| (Reverse(shown.occurrences), shown.document, shown.at);
            (order(a), &a.message, a.stops).cmp(&(order(b), &b.message, b.stops))
        });
        self.shown.truncate(most);
    }
}

/// References of all documents to one object.
struct OpenTarget {
    count: u64,
    first: (usize, u64),
    element: Arc<str>,
    version_differs: bool,
    local: bool,
}

struct Gathered {
    examples: usize,
    documents: u64,
    bytes: u64,
    objects: u64,
    remembered: usize,
    references: u64,
    unchecked: u64,
    rules: Vec<OfRule>,
    open: Map<Target, OpenTarget>,
    known: Vec<Known>,
    fast: Pairs,
    trips: Trips,
    stops: Stops,
}

impl Gathered {
    fn new(examples: usize) -> Self {
        Self {
            examples,
            documents: 0,
            bytes: 0,
            objects: 0,
            remembered: 0,
            references: 0,
            unchecked: 0,
            rules: Rule::ALL.iter().map(|_| OfRule::default()).collect(),
            open: Map::default(),
            known: Vec::new(),
            fast: Pairs::default(),
            trips: Trips::default(),
            stops: Stops::default(),
        }
    }

    fn add(&mut self, document: usize, facts: crate::scan::Facts) -> Result<(), Error> {
        self.documents += u64::from(facts.complete);
        self.bytes += facts.bytes;
        self.objects += facts.objects;
        self.references += facts.references;
        for (of_rule, count) in self.rules.iter_mut().zip(facts.counts) {
            of_rule.count += count;
            of_rule.occurrences += count;
        }
        for hit in facts.hits {
            if let Some(of_rule) = self.rules.get_mut(hit.rule.index()) {
                of_rule.show(
                    Shown { occurrences: 1, document, at: hit.at, message: hit.message, stops: None },
                    self.examples,
                );
            }
        }
        for (target, open) in facts.open {
            let first = (document, open.at);
            let all = self.open.entry(target).or_insert_with(|| OpenTarget {
                count: 0,
                first,
                element: open.element.clone(),
                version_differs: false,
                local: true,
            });
            all.count += open.count;
            if first < all.first {
                (all.first, all.element) = (first, open.element);
            }
            all.version_differs |= open.version_differs;
            all.local &= open.local;
        }
        for (pair, mut fast) in facts.fast {
            fast.first.0 = document;
            for stop in &mut fast.stops {
                stop.from.0 = document;
            }
            add_pair(&mut self.fast, pair, fast);
        }
        extend(&mut self.trips, facts.trips, document);
        self.stops.extend(facts.stops, document);
        if [self.trips.len(), self.stops.len(), self.fast.len()].iter().any(|len| *len > limits::TRIPS) {
            return Err(Error::Limit { what: "stops and trips between them", limit: limits::TRIPS });
        }
        self.remembered += facts.remembered;
        if self.remembered > limits::REMEMBERED {
            return Err(Error::Limit { what: "objects to remember", limit: limits::REMEMBERED });
        }
        if self.open.len() > limits::OPEN_REFERENCES {
            return Err(Error::Limit {
                what: "different objects referenced across documents",
                limit: limits::OPEN_REFERENCES,
            });
        }
        Ok(())
    }

    /// Judges what the documents could not settle on their own.
    fn settle(&mut self) {
        judge(std::mem::take(&mut self.trips), &std::mem::take(&mut self.stops), &mut self.fast);
        if let Some(of_rule) = self.rules.get_mut(Rule::TooFast.index()) {
            for fast in std::mem::take(&mut self.fast).into_values() {
                of_rule.count += 1;
                of_rule.occurrences += fast.count;
                let time = match fast.seconds {
                    1 => "1 second".into(),
                    60 => "1 minute".into(),
                    seconds if seconds % 60 == 0 => format!("{} minutes", number(u64::from(seconds / 60))),
                    seconds => format!("{} seconds", number(u64::from(seconds))),
                };
                let shown = Shown {
                    occurrences: fast.count,
                    document: fast.first.0,
                    at: fast.first.1,
                    message: format!("{} km in {time}", number(fast.kilometres.round() as u64)),
                    stops: Some(fast.stops.map(|stop| stop.from)),
                };
                of_rule.show(shown, self.examples);
            }
        }
        for (target, open) in std::mem::take(&mut self.open) {
            let found = self.known.iter().any(|known| known.resolves(target));
            let rule = match target.how {
                _ if !found && open.local => {
                    self.unchecked += open.count;
                    continue;
                }
                How::Outside if found => continue,
                How::Outside => Rule::RefExternal,
                How::Inside if found => Rule::RefOutside,
                How::Inside
                    if open.version_differs || self.known.iter().any(|known| known.has_id(target.id)) =>
                {
                    Rule::RefVersion
                }
                How::Inside => Rule::RefMissing,
            };
            if let Some(of_rule) = self.rules.get_mut(rule.index()) {
                of_rule.count += 1;
                of_rule.occurrences += open.count;
                let (document, at) = open.first;
                *of_rule.elements.entry(open.element).or_default() += 1;
                let shown =
                    Shown { occurrences: open.count, document, at, message: String::new(), stops: None };
                of_rule.show(shown, self.examples);
            }
        }
        self.known.clear();
        for of_rule in &mut self.rules {
            of_rule.cut(self.examples);
        }
    }
}

/// Findings about identifiers get their message late: the check itself knows only hashes.
fn message(rule: Rule, message: String, found: &Found) -> String {
    let version = |version: &Option<String>| match version {
        Some(version) => format!(" in version {}", shorten(version)),
        None => String::new(),
    };
    let reference = match found.reference.as_str() {
        "" => "without a name: `ref` is empty".into(),
        reference => shorten(reference),
    };
    match rule {
        Rule::RefMissing => format!("no object {reference}"),
        Rule::RefVersion => format!("no object {reference}{}", version(&found.version)),
        Rule::RefOutside => format!("{reference} is defined in another document"),
        Rule::RefExternal => format!("no object {reference}{}", version(&found.version_ref)),
        Rule::IdDuplicate => format!("{}{} was defined before", shorten(&found.id), version(&found.version)),
        _ => message,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use std::fs;

    use super::*;

    /// The limits on counts are smaller here, see `limits.rs`.
    fn check(name: &str, files: impl Iterator<Item = (String, String)>) -> Result<Report, Error> {
        let folder = std::env::temp_dir().join(format!("netex-{}-{name}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for (name, content) in files {
            let content = format!(
                "<PublicationDelivery xmlns='http://www.netex.org.uk/netex'>{content}</PublicationDelivery>"
            );
            fs::write(folder.join(name), content).unwrap();
        }
        let report = crate::check(&folder);
        fs::remove_dir_all(&folder).unwrap();
        report
    }

    fn many(numbers: std::ops::Range<usize>, tag: &str) -> String {
        numbers.map(|n| format!("<{tag}='{n}' version='1'/>")).collect()
    }

    #[track_caller]
    fn over(report: Result<Report, Error>, of: &str) {
        match report {
            Err(Error::Limit { what, .. }) => assert_eq!(what, of),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_delivery_has_so_many_files() {
        let files =
            |count, kind| (0..count).map(move |n| (format!("{n}.{kind}"), format!("<Line id='{n}'/>")));
        assert!(check("files", files(100, "xml")).unwrap().accepted);
        over(check("files", files(101, "xml")), "files");
        // Those that are no documents count too: the walk ends, and what lies behind was not seen.
        over(check("files", files(101, "txt").chain(files(1, "xml"))), "files");
    }

    #[test]
    fn references_across_documents_are_limited() {
        let file = |n: usize| (format!("{n}.xml"), many(n * 900..(n + 1) * 900, "LineRef ref"));
        assert_eq!(check("open", (0..1).map(file)).unwrap().rules.first().unwrap().count, 900);
        over(check("open", (0..2).map(file)), "different objects referenced across documents");
    }

    #[test]
    fn objects_across_documents_are_limited() {
        let file = |n: usize| (format!("{n}.xml"), many(0..1_000, "Line id"));
        assert!(check("known", (0..3).map(file)).unwrap().accepted);
        over(check("known", (0..4).map(file)), "objects to remember");
    }

    #[test]
    fn stops_and_trips_across_documents_are_limited() {
        let file = |n: usize| {
            let place = "><Centroid><Location><Longitude>7</Longitude><Latitude>47</Latitude></Location></Centroid></Quay";
            let quays = (n * 300..(n + 1) * 300).map(|n| format!("<Quay id='{n}'{place}>")).collect();
            (format!("{n}.xml"), quays)
        };
        assert!(check("stops", (0..3).map(file)).unwrap().accepted);
        over(check("stops", (0..4).map(file)), "stops and trips between them");
    }

    #[test]
    fn one_document_holds_so_many_entries() {
        for tag in ["Line id", "LineRef ref"] {
            let one =
                |count| check("entries", std::iter::once(("a.xml".into(), many(0..count, tag)))).unwrap();
            assert_eq!(one(1_000).documents, 1);
            let report = one(1_001);
            let first = report.rules.first().unwrap();
            assert_eq!((report.accepted, report.documents, first.rule), (false, 0, Rule::Unreadable));
            assert!(first.findings.first().unwrap().message.contains("1,000"), "{report}");
        }
    }
}
