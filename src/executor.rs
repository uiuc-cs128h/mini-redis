
    
use crate::command::{Command, parse_command};
use crate::storage::{Persist, Storage};
use std::time::Duration;

//the input here is ParseCommand's output
//alt storage accordingly
//output string for users

//runs a parsed command against the store and returns the reply to send
pub fn execute<P: Persist>(cmd: Command, storage: &mut Storage<P>) -> String {
    match cmd {
        Command::Set { key, value, ex } => {
            let result = storage.set(key, value, ex.map(Duration::from_secs));
            match result {
                Ok(()) => "OK".to_string(),
                Err(e) => format!("(error) failed to save: {e}"),
            }
        }
        Command::Get { key } => match storage.get(&key) {
            Some(value) => value,
            None => "(nil)".to_string(),
        },
        Command::Del { key } => {
            let result = storage.del(&key);
            match result {
                Ok(true) => "1".to_string(),
                Ok(false) => "0".to_string(),
                Err(e) => format!("(error) failed to save: {e}"),
            }
        }
    }
}

// parses one raw line from a client and runs it
pub fn handle_line<P: Persist>(input: &str, storage: &mut Storage<P>) -> String {
    match parse_command(input.trim()) {
        Ok(cmd) => execute(cmd, storage),
        Err(e) => format!("(error) {e}"),
    }
}

// Unit tests for end-to-end command execution and formatted client responses.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Entry;
    use std::collections::HashMap;
    use std::io;
    use std::thread;
    use std::time::Duration;

    // Mock persistence layer that loads cleanly but always fails on save to test error propagation.
    struct FailingPersist;

    impl Persist for FailingPersist {
        fn load(&mut self) -> io::Result<HashMap<String, Entry>> {
            Ok(HashMap::new())
        }

        fn save(&mut self, _data: &HashMap<String, Entry>) -> io::Result<()> {
            Err(io::Error::new(io::ErrorKind::PermissionDenied, "disk full"))
        }
    }

    // --- Basic command execution tests ---

    // Verifies that repeated SET commands overwrite the stored value.
    #[test]
    fn overwrite_value() {
        let mut s = Storage::new();
        handle_line("SET k v1", &mut s);
        handle_line("SET k v2", &mut s);
        assert_eq!(handle_line("GET k", &mut s), "v2");
    }

    // Verifies that GET returns "(nil)" after a key has been deleted.
    #[test]
    fn get_after_del_is_nil() {
        let mut s = Storage::new();
        handle_line("SET k v", &mut s);
        handle_line("DEL k", &mut s);
        assert_eq!(handle_line("GET k", &mut s), "(nil)");
    }

    // Verifies that deleting one key does not affect other stored keys.
    #[test]
    fn keys_are_independent() {
        let mut s = Storage::new();
        handle_line("SET a 1", &mut s);
        handle_line("SET b 2", &mut s);
        handle_line("DEL a", &mut s);
        assert_eq!(handle_line("GET a", &mut s), "(nil)");
        assert_eq!(handle_line("GET b", &mut s), "2");
    }

    #[test]
    fn command_is_case_insensitive() {
        let mut s = Storage::new();
        assert_eq!(handle_line("set k v", &mut s), "OK");
        assert_eq!(handle_line("GeT k", &mut s), "v");
        assert_eq!(handle_line("dEl k", &mut s), "1");
    }

    // Verifies that command names are matched case-insensitively.
    #[test]
    fn key_is_case_sensitive() {
        let mut s = Storage::new();
        handle_line("SET Name v", &mut s);
        assert_eq!(handle_line("GET name", &mut s), "(nil)");
    }

    // Verifies that leading/trailing whitespace and newlines are handled cleanly.
    #[test]
    fn extra_whitespace_and_newline() {
        let mut s = Storage::new();
        assert_eq!(handle_line("   SET   k   v   \n", &mut s), "OK");
        assert_eq!(handle_line("GET k\n", &mut s), "v");
    }

    // --- Expiration / TTL  tests ---

    // Verifies that SET with EX succeeds and the value is immediately readable.
    #[test]
    fn set_with_ex_returns_ok_and_readable() {
        let mut s = Storage::new();
        assert_eq!(handle_line("SET k v EX 10", &mut s), "OK");
        assert_eq!(handle_line("GET k", &mut s), "v");
    }

    // Verifies that GET returns "(nil)" once the key's TTL elapses.
    #[test]
    fn key_expires() {
        let mut s = Storage::new();
        handle_line("SET k v EX 1", &mut s);
        thread::sleep(Duration::from_millis(1100));
        assert_eq!(handle_line("GET k", &mut s), "(nil)");
    }

    // Verifies that DEL on an already-expired key reports 0 deletions.
    #[test]
    fn del_expired_key_returns_0() {
        let mut s = Storage::new();
        handle_line("SET k v EX 1", &mut s);
        thread::sleep(Duration::from_millis(1100));
        assert_eq!(handle_line("DEL k", &mut s), "0");
    }

    // Verifies that overwriting a key without EX removes its existing TTL.
    #[test]
    fn overwrite_without_ex_clears_ttl() {
        let mut s = Storage::new();
        handle_line("SET k v1 EX 1", &mut s);
        handle_line("SET k v2", &mut s);
        thread::sleep(Duration::from_millis(1100));
        assert_eq!(handle_line("GET k", &mut s), "v2");
    }

// --- Error handling tests ---

    // Verifies that empty or whitespace-only inputs return an empty command error.
    #[test]
    fn empty_command() {
        let mut s = Storage::new();
        assert_eq!(handle_line("", &mut s), "(error) empty command");
        assert_eq!(handle_line("   \n", &mut s), "(error) empty command");
    }

    // Verifies that unrecognized commands produce a formatted error message.
    #[test]
    fn unknown_command() {
        let mut s = Storage::new();
        let reply = handle_line("PING", &mut s);
        assert!(reply.starts_with("(error)"));
        assert!(reply.contains("unknown command"));
    }

    // Verifies error formatting when commands receive an invalid argument count.
    #[test]
    fn wrong_number_of_args() {
        let mut s = Storage::new();
        for input in ["SET", "SET k", "GET", "GET a b", "DEL", "DEL a b"] {
            let reply = handle_line(input, &mut s);
            assert!(
                reply.contains("wrong number of arguments"),
                "input: {input}, reply: {reply}"
            );
        }
    }

    // Verifies error formatting for zero, negative, or non-numeric EX values.

    #[test]
    fn invalid_ex_values() {
        let mut s = Storage::new();
        for input in ["SET k v EX 0", "SET k v EX -5", "SET k v EX abc"] {
            let reply = handle_line(input, &mut s);
            assert!(
                reply.contains("invalid expire time"),
                "input: {input}, reply: {reply}"
            );
        }
    }

    // Verifies that invalid SET options return a syntax errror.
    #[test]
    fn syntax_error_on_bad_option() {
        let mut s = Storage::new();
        let reply = handle_line("SET k v PX 10", &mut s);
        assert!(reply.contains("syntax error"));
    }

    // Verifies that a failed command leaves existing storage state unchanged.
    #[test]
    fn error_does_not_change_storage() {
        let mut s = Storage::new();
        handle_line("SET k v", &mut s);
        handle_line("SET k v2 EX 0", &mut s);
        assert_eq!(handle_line("GET k", &mut s), "v");
    }

    // Verifies that persistence write failures during SET and DEL are surfaced as errors.
    #[test]
    fn persist_save_failure_returns_error() {
        let mut s = Storage::with_persist(FailingPersist).unwrap();
        let set_reply = handle_line("SET k v", &mut s);
        assert!(set_reply.starts_with("(error) failed to save:"));

        let del_reply = handle_line("DEL k", &mut s);
        assert!(del_reply.starts_with("(error) failed to save: "));
    }
}
