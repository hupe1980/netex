//! Reading of a delivery, object by object.

use std::{
    collections::VecDeque,
    fmt,
    io::Read as _,
    marker::PhantomData,
    path::Path,
    sync::{
        Arc, Condvar, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use crate::{
    Error,
    check::threads,
    element::Element,
    kinds::Kind,
    limits,
    locate::locate,
    source::{DocumentReader, Source},
    walk::walk,
    xml::Fault,
};

/// Bytes of objects that are passed on together: enough that passing them costs nothing beside reading them.
const BATCH_BYTES: usize = 128 << 10;

/// Reads all objects of one kind: documents ordered by name, objects in document order.
///
/// ```no_run
/// for line in netex::read::<netex::Line>("delivery.zip")? {
///     let line = line?;
///     println!("{:?} {:?}", line.public_code(), line.name());
/// }
/// # Ok::<(), netex::Error>(())
/// ```
///
/// `read::<Element>` returns every object that is in a list of a frame, such as `lines` or `vehicleJourneys`, or directly
/// in a frame, followed by the frame itself. Nested objects stay inside their parent: a quay is part of its stop place.
/// To read several kinds in one pass, use [`Read::only`].
///
/// # Errors
///
/// When the delivery cannot be opened. If a document cannot be read, the iterator returns [`Error::Unreadable`].
pub fn read<K: Kind>(path: impl AsRef<Path>) -> Result<Reader<K>, Error> {
    let read = Read::new();
    let read = if K::NAMES.is_empty() { read } else { read.only(K::NAMES.iter().copied()) };
    read.run(path.as_ref())
}

/// A configurable reader.
///
/// ```no_run
/// use netex::Read;
///
/// for element in Read::new().only(["Notice", "VehicleType"]).open("delivery.zip")? {
///     println!("{}", element?);
/// }
/// # Ok::<(), netex::Error>(())
/// ```
#[derive(Clone, Debug, Default)]
#[must_use = "nothing is read before it is opened"]
pub struct Read {
    only: Option<Vec<String>>,
    threads: usize,
}

impl Read {
    /// A reader for every object, with one thread per core.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns only elements with these names, at any depth. This is much faster, as nothing else is built. A match inside
    /// another match is not returned separately.
    pub fn only(mut self, names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.only.get_or_insert_default().extend(names.into_iter().map(Into::into));
        self
    }

    /// How many threads to use. 0, the default, means one per core. The result does not depend on it.
    pub fn threads(mut self, threads: usize) -> Self {
        self.threads = threads;
        self
    }

    /// Opens an XML document, a folder including subfolders, or a zip archive.
    ///
    /// # Errors
    ///
    /// When it cannot be opened, holds no document, or is beyond a limit.
    pub fn open(self, path: impl AsRef<Path>) -> Result<Reader<Element>, Error> {
        self.run(path.as_ref())
    }

    fn run<K: Kind>(self, path: &Path) -> Result<Reader<K>, Error> {
        let source = Source::open(path)?;
        let threads = threads(self.threads, source.documents.len());
        let room = Room {
            waiting: Mutex::default(),
            changed: Condvar::new(),
            limit: threads * limits::WAITING_BYTES,
        };
        let shared = Arc::new(Shared { source, only: self.only, stop: AtomicBool::new(false), room });
        let (jobs, waiting) = channel();
        let waiting = Arc::new(Mutex::new(waiting));
        // Opened here, so that an archive that cannot be read is an error now.
        let workers = (0..threads)
            .map(|_| {
                let (shared, waiting) = (shared.clone(), waiting.clone());
                let mut reader = shared.source.reader()?;
                Ok(thread::spawn(move || work(&shared, &mut reader, &waiting)))
            })
            .collect::<Result<_, Error>>()?;
        Ok(Reader {
            shared,
            jobs: Some(jobs),
            workers,
            next: 0,
            ahead: threads * 4,
            open: VecDeque::new(),
            batch: Vec::new().into_iter(),
            kind: PhantomData,
        })
    }
}

/// An iterator over the objects of a delivery, read ahead by background threads.
///
/// After an [`Error::Unreadable`] it continues with the next document. Dropping it stops the threads.
#[must_use = "it reads as it is iterated"]
pub struct Reader<K> {
    shared: Arc<Shared>,
    jobs: Option<Sender<Job>>,
    workers: Vec<JoinHandle<()>>,
    /// The next document to give to a thread.
    next: usize,
    /// How many documents may be open.
    ahead: usize,
    /// Documents being read, in their order.
    open: VecDeque<Receiver<Part>>,
    batch: std::vec::IntoIter<Element>,
    kind: PhantomData<fn() -> K>,
}

struct Shared {
    source: Source,
    only: Option<Vec<String>>,
    stop: AtomicBool,
    room: Room,
}

/// Room for objects that wait. The document whose turn it is has some of its own, or everybody would wait for it.
struct Room {
    waiting: Mutex<Waiting>,
    changed: Condvar,
    limit: usize,
}

#[derive(Default)]
struct Waiting {
    bytes: usize,
    /// The document whose turn it is.
    turn: usize,
    over: bool,
}

impl Room {
    /// Waits for room. `false` if nobody takes objects any more.
    fn enter(&self, document: usize, bytes: usize) -> bool {
        let full = |waiting: &mut Waiting| {
            if document == waiting.turn {
                // The others stay below the limit, so beyond it there is something of this document to take.
                !waiting.over && waiting.bytes > self.limit + limits::WAITING_BYTES
            } else {
                !waiting.over && waiting.bytes + bytes > self.limit
            }
        };
        let waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        let mut waiting = self.changed.wait_while(waiting, full).unwrap_or_else(PoisonError::into_inner);
        waiting.bytes += bytes;
        !waiting.over
    }

    fn change(&self, change: impl FnOnce(&mut Waiting)) {
        change(&mut self.waiting.lock().unwrap_or_else(PoisonError::into_inner));
        self.changed.notify_all();
    }
}

struct Job {
    document: usize,
    to: Sender<Part>,
}

enum Part {
    Objects(Vec<Element>, usize),
    /// The document cannot be read further. Boxed, as it is rare.
    Fault(Box<Error>),
    /// The document was read to its end. Without this, its thread failed.
    End,
}

fn work(shared: &Shared, reader: &mut DocumentReader, waiting: &Mutex<Receiver<Job>>) {
    loop {
        let job = waiting.lock().unwrap_or_else(PoisonError::into_inner).recv();
        let Ok(Job { document, to }) = job else { return };
        let last = read_document(shared, reader, document, &to);
        // Nobody listens when the reader was dropped.
        let _ = to.send(last);
    }
}

fn read_document(shared: &Shared, reader: &mut DocumentReader, index: usize, to: &Sender<Part>) -> Part {
    let Some(document) = shared.source.documents.get(index) else { return Part::End };
    let mut batch = Vec::new();
    let mut bytes = 0;
    let send = |batch, bytes| shared.room.enter(index, bytes) && to.send(Part::Objects(batch, bytes)).is_ok();
    let name: Arc<str> = document.name.as_str().into();
    let result = match reader.open(document) {
        Ok(input) => walk(input, &name, shared.only.as_deref(), &shared.stop, |element| {
            bytes += element.size();
            batch.push(element);
            if bytes < BATCH_BYTES {
                return true;
            }
            send(std::mem::take(&mut batch), std::mem::take(&mut bytes))
        }),
        Err(error) => Err((0, Fault::Unreadable(error.to_string()))),
    };
    if !batch.is_empty() && !send(batch, bytes) {
        return Part::End;
    }
    match result {
        Ok(()) => Part::End,
        Err((_, Fault::Stopped)) => Part::Fault(Box::new(Error::Stopped)),
        Err((at, Fault::Unreadable(reason))) => {
            // Lines are counted only now that one is needed.
            let place = reader.open(document).ok().and_then(|input| {
                locate(input.take(limits::DOCUMENT_BYTES), &document.name, &[at], &shared.stop).pop()
            });
            let (line, column) = place.map_or((0, 0), |found| (found.place.line, found.place.column));
            Part::Fault(Box::new(Error::Unreadable { document: document.name.clone(), line, column, reason }))
        }
    }
}

impl<K: Kind> Reader<K> {
    /// The next object, or `None` if there was none within the time given.
    #[doc(hidden)]
    pub fn next_within(&mut self, time: Duration) -> Option<Option<Result<K, Error>>> {
        loop {
            if let Some(element) = self.batch.next() {
                match K::from_element(&element) {
                    Some(object) => return Some(Some(Ok(object))),
                    None => continue,
                }
            }
            self.send_ahead();
            let Some(first) = self.open.front() else { return Some(None) };
            match first.recv_timeout(time) {
                Ok(Part::Objects(batch, bytes)) => {
                    self.shared.room.change(|waiting| waiting.bytes = waiting.bytes.saturating_sub(bytes));
                    self.batch = batch.into_iter();
                }
                Ok(Part::End) => self.go_on(),
                Ok(Part::Fault(error)) => {
                    self.go_on();
                    return Some(Some(Err(*error)));
                }
                Err(RecvTimeoutError::Timeout) => return None,
                Err(RecvTimeoutError::Disconnected) => {
                    self.end();
                    return Some(Some(Err(Error::Failed)));
                }
            }
        }
    }

    fn go_on(&mut self) {
        self.open.pop_front();
        self.shared.room.change(|waiting| waiting.turn += 1);
    }

    fn send_ahead(&mut self) {
        while self.open.len() < self.ahead
            && self.next < self.shared.source.documents.len()
            && let Some(jobs) = &self.jobs
        {
            let (to, from) = channel();
            // Without a thread left, the closed channel says so.
            let _ = jobs.send(Job { document: self.next, to });
            self.open.push_back(from);
            self.next += 1;
        }
    }
}

impl<K> Reader<K> {
    fn end(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared.room.change(|waiting| waiting.over = true);
        self.jobs = None;
        self.open.clear();
        self.next = usize::MAX;
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

impl<K> Drop for Reader<K> {
    fn drop(&mut self) {
        self.end();
    }
}

impl<K: Kind> Iterator for Reader<K> {
    type Item = Result<K, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(next) = self.next_within(Duration::from_secs(3600)) {
                return next;
            }
        }
    }
}

impl<K> fmt::Debug for Reader<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reader")
            .field("documents", &self.shared.source.documents.len())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_caller_holds_the_readers_back() {
        let folder = std::env::temp_dir().join(format!("netex-slow-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let line = format!("<Line id='1'><Name>{}</Name></Line>", "x".repeat(1000));
        let document = format!(
            "<PublicationDelivery xmlns='http://www.netex.org.uk/netex'><ServiceFrame><lines>{}</lines>\
             </ServiceFrame></PublicationDelivery>",
            line.repeat(2_000)
        );
        for name in ["1.xml", "2.xml", "3.xml", "4.xml"] {
            std::fs::write(folder.join(name), &document).unwrap();
        }
        let mut reader = Read::new().threads(2).open(&folder).unwrap();
        assert!(reader.next().unwrap().is_ok());
        thread::sleep(Duration::from_millis(300));
        let waiting = reader.shared.room.waiting.lock().unwrap().bytes;
        let most = 3 * limits::WAITING_BYTES + 2 * BATCH_BYTES;
        assert!(waiting > 0 && waiting <= most, "{waiting} of 8 MB wait, {most} may");
        assert_eq!(reader.filter(|element| element.as_ref().unwrap().tag() == "Line").count(), 7_999);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
