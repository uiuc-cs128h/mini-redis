//In-memory key-value storage with optional expiration (TTL) and pluggable persistence
//input sec(u64)
//storage set needs Duration
//and is stored as Instant
use std::collections::HashMap;
use std::fs;
use std::io::{self, ErrorKind};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

// One stored value. If it has a TTL, the moment it expires.
pub struct Entry {
    pub value: String,
    pub expire_at: Option<Instant>,
}

// Returns true once the expiry moment has been reached
impl Entry {
    fn is_expired(&self) -> bool {
        match self.expire_at {
            Some(expire_at) => expire_at <= Instant::now(),
            None => false,
        }
    }
}

// a Storage loads its data at startup and saves it after each change.
pub trait Persist {
    //Returns the data to start with
    fn load(&mut self) -> io::Result<HashMap<String, Entry>>;
    fn save(&mut self, data: &HashMap<String, Entry>) -> io::Result<()>;
}

pub struct NoPersist;

impl Persist for NoPersist {
    fn load(&mut self) -> io::Result<HashMap<String, Entry>> {
        Ok(HashMap::new())
    }

    fn save(&mut self, _data: &HashMap<String, Entry>) -> io::Result<()> {
        Ok(())
    }
}

//persistence to a plain text file
pub struct FilePersist {
    path: String,
}

impl FilePersist {
    pub fn new(path: &str) -> Self {
        FilePersist {
            path: path.to_string(),
        }
    }
}

impl Persist for FilePersist {
    //Reads the file into a map
    fn load(&mut self) -> io::Result<HashMap<String, Entry>> {
        let mut data = HashMap::new();

        let contents = match fs::read_to_string(&self.path) {
            Ok(contents) => contents,
            Err(error) => {
                // for first run, no file yet is normal, so not an error
                if error.kind() == ErrorKind::NotFound {
                    return Ok(data);
                } else {
                    return Err(error);
                }
            }
        };

        for line in contents.lines() {
            if line.is_empty() {
                continue;
            }

            let parts: Vec<&str> = line.split(' ').collect();
            if parts.len() != 3 {
                return Err(bad_line_error(line));
            }
            let key = parts[0].to_string();
            let value = parts[1].to_string();
            let expiry = parts[2];

            let expire_at = if expiry == "-" {
                None
            } else {
                let unix_millis = match expiry.parse::<u64>() {
                    Ok(number) => number,
                    Err(_) => return Err(bad_line_error(line)),
                };
                match unix_millis_to_instant(unix_millis) {
                    Some(instant) => Some(instant),
                    None => continue,
                }
            };

            data.insert(key, Entry { value, expire_at });
        }

        Ok(data)
    }

    // Rewrites the whole file from data
    fn save(&mut self, data: &HashMap<String, Entry>) -> io::Result<()> {
        let mut contents = String::new();

        for (key, entry) in data {
            if entry.is_expired() {
                continue;
            }
            let expiry = match entry.expire_at {
                Some(instant) => instant_to_unix_millis(instant).to_string(),
                None => String::from("-"),
            };
            contents.push_str(&format!("{key} {} {expiry}\n", entry.value));
        }

        // Write to a temporary file, then rename it over the real one. The rename replaces the file in one step, so a crash mid-write leaves the old file intact instead of a half-written one.
        let temp_path = format!("{}.tmp", self.path);
        fs::write(&temp_path, contents)?;
        fs::rename(&temp_path, &self.path)?;
        Ok(())
    }
}

//Builds the error returned when a line in the data file can't be parsed
fn bad_line_error(line: &str) -> io::Error {
    io::Error::new(
        ErrorKind::InvalidData,
        format!("bad line in data file: '{line}'"),
    )
}

//Current wall-clock time in milliseconds since the Unix epoch (falls back to 0 if the system clock is set before 1970)
fn current_unix_millis() -> u64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_millis() as u64,
        Err(_) => 0,
    }
}

//Converts an Instant to Unix milliseconds by adding the time remaining until it to the current time
fn instant_to_unix_millis(instant: Instant) -> u64 {
    let time_left = instant.saturating_duration_since(Instant::now());
    current_unix_millis() + time_left.as_millis() as u64
}

//Converts Unix milliseconds back to an Instant
fn unix_millis_to_instant(unix_millis: u64) -> Option<Instant> {
    let now = current_unix_millis();
    if unix_millis <= now {
        return None;
    }
    let time_left = Duration::from_millis(unix_millis - now);
    Some(Instant::now() + time_left)
}

//The key-value store
pub struct Storage<P: Persist = NoPersist> {
    data: HashMap<String, Entry>,
    persist: P,
}

impl Storage<NoPersist> {
    pub fn new() -> Self {
        Storage {
            data: HashMap::new(),
            persist: NoPersist,
        }
    }
}

impl Default for Storage<NoPersist> {
    fn default() -> Self {
        Storage::new()
    }
}

//Opens a file-backed store, loading any data already saved at path
impl Storage<FilePersist> {
    pub fn open(path: &str) -> io::Result<Self> {
        let persist = FilePersist::new(path);
        Storage::with_persist(persist)
    }
}

impl<P: Persist> Storage<P> {
    //Creates a store using any Persist implementation
    pub fn with_persist(mut persist: P) -> io::Result<Self> {
        let data = persist.load()?;
        Ok(Storage { data, persist })
    }

    //set, get, delete
    
    pub fn set(&mut self, k: String, v: String, d: Option<Duration>) -> io::Result<()> {
        let mut expire_at = None;
        if let Some(duration) = d {
            expire_at = Some(Instant::now() + duration);
        }
        let entry = Entry {
            value: v,
            expire_at,
        };
        self.data.insert(k, entry);
        self.persist.save(&self.data)
    }

    //lazy expiraton
    pub fn get(&mut self, k: &str) -> Option<String> {
        self.remove_if_expired(k);
        if let Some(entry) = self.data.get(k) {
            return Some(entry.value.clone());
        }
        None
    }

    pub fn del(&mut self, k: &str) -> io::Result<bool> {
        self.remove_if_expired(k);
        if !self.data.contains_key(k) {
            return Ok(false);
        }
        self.data.remove(k);
        self.persist.save(&self.data)?;
        Ok(true)
    }

    fn remove_if_expired(&mut self, k: &str) {
        let mut expired = false;
        if let Some(entry) = self.data.get(k) {
            expired = entry.is_expired();
        }
        if expired {
            self.data.remove(k);
        }
    }
}

// Unit tests for in-memory storage, lazy expiration, and file-backed persistence.
#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    // verifies that missing keys return None and stored keys can be retrieved.
    #[test]
    fn test_set_and_get() {
        let mut store = Storage::new();
        assert_eq!(store.get("name"), None);

        store
            .set("name".to_string(), "CS199".to_string(), None)
            .unwrap();
        assert_eq!(store.get("name"), Some("CS199".to_string()));
    }

    // Verifies that setting an existing key overwrites its previous value.
    #[test]
    fn test_overwrite_key() {
        let mut store = Storage::new();
        store.set("k".to_string(), "v1".to_string(), None).unwrap();
        store.set("k".to_string(), "v2".to_string(), None).unwrap();
        assert_eq!(store.get("k"), Some("v2".to_string()));
    }

    // Verifies that deleting an existing key returns true and deleting a missing key returns false.
    #[test]
    fn test_del() {
        let mut store = Storage::new();
        store.set("k".to_string(), "v1".to_string(), None).unwrap();
        assert!(store.del("k").unwrap());
        assert_eq!(store.get("k"), None);
        assert!(!store.del("k").unwrap());
    }

    // Verifies that a key with a TTL is readable before expiry and returns None after expiry.
    #[test]
    fn test_expiration() {
        let mut store = Storage::new();
        store
            .set(
                "temp".to_string(),
                "data".to_string(),
                Some(Duration::from_millis(50)),
            )
            .unwrap();
        assert_eq!(store.get("temp"), Some("data".to_string()));
        thread::sleep(Duration::from_millis(70));
        assert_eq!(store.get("temp"), None);
    }

     // Verifies that overwriting a key without a TTL clears its previous expiration.
    #[test]
    fn test_overwrite_clears_expiration() {
        let mut store = Storage::new();
        store
            .set(
                "k".to_string(),
                "v1".to_string(),
                Some(Duration::from_millis(50)),
            )
            .unwrap();
        store.set("k".to_string(), "v2".to_string(), None).unwrap();

        thread::sleep(Duration::from_millis(70));
        assert_eq!(store.get("k"), Some("v2".to_string()));
    }

    fn temp_file_path(name: &str) -> String {
        let path = std::env::temp_dir().join(format!(
            "mini_redis_storage_{}_{}.db",
            std::process::id(),
            name
        ));
        path.to_string_lossy().into_owned()
    }
// --- File persistence tests ---

    // Helper that creates a unique temporarry database path scoped to the current process.

    // Verifies that SET and DEL mutations persist to disk and reload accurately.
    #[test]
    fn test_file_persist_save_and_reload() {
        let path = temp_file_path("save_reload");
        let _ = fs::remove_file(&path);

        {
            let mut store = Storage::open(&path).unwrap();
            store.set("a".to_string(), "1".to_string(), None).unwrap();
            store.set("b".to_string(), "2".to_string(), None).unwrap();
            assert!(store.del("a").unwrap());
        }

        let mut reloaded = Storage::open(&path).unwrap();
        assert_eq!(reloaded.get("a"), None);
        assert_eq!(reloaded.get("b"), Some("2".to_string()));

        let _ = fs::remove_file(&path);
    }

    // Verifies that expired keys are discarded on reload while unexpired keys remain valid.
    #[test]
    fn test_file_persist_expiration() {
        let path = temp_file_path("expiration");
        let _ = fs::remove_file(&path);

        {
            let mut store = Storage::open(&path).unwrap();
            store
                .set(
                    "short".to_string(),
                    "bye".to_string(),
                    Some(Duration::from_millis(50)),
                )
                .unwrap();
            store
                .set(
                    "long".to_string(),
                    "stay".to_string(),
                    Some(Duration::from_secs(10)),
                )
                .unwrap();
        }

        thread::sleep(Duration::from_millis(80));

        let mut reloaded = Storage::open(&path).unwrap();
        assert_eq!(reloaded.get("short"), None);
        assert_eq!(reloaded.get("long"), Some("stay".to_string()));

        let _ = fs::remove_file(&path);
    }

    // Verifies that opening a non-existent persistence file initializes an empty store.
    #[test]
    fn test_file_persist_missing_file_starts_empty() {
        let path = temp_file_path("missing");
        let _ = fs::remove_file(&path);

        let mut store = Storage::open(&path).unwrap();
        assert_eq!(store.get("anything"), None);
    }

    // Verifies that loading a malformed persistence file returns an InvalidData IO error.
    #[test]
    fn test_file_persist_corrupted_file_returns_error() {
        let path = temp_file_path("corrupted");
        fs::write(&path, "broken line\n").unwrap();

        let result = Storage::open(&path);
        assert!(result.is_err());
        assert_eq!(result.err().unwrap().kind(), ErrorKind::InvalidData);

        let _ = fs::remove_file(&path);
    }
}
