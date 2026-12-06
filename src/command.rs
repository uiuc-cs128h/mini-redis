//! command parser
//! convert a line of user input into a `Command`, or a `ParseError` if invalid
//!
//! Supported commands:
//! ```text
//! SET <key> <value>
//! SET <key> <value> EX <seconds>
//! GET <key>
//! DEL <key>
//! ```
use std::fmt;

/// supported command types
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Set {
        key: String,
        value: String,
        ex: Option<u64>,
    },
    Get {
        key: String,
    },
    Del {
        key: String,
    },
}

/// error types
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    EmptyCommand,
    UnknownCommand(String),
    WrongArgs(&'static str),
    InvalidEx(String),
    SyntaxError,
}

// readable messages for parse errors
impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::EmptyCommand => write!(f, "empty command"),
            ParseError::UnknownCommand(cmd) => write!(f, "unknown command '{cmd}'"),
            ParseError::WrongArgs(cmd) => write!(f, "wrong number of arguments for '{cmd}'"),
            ParseError::InvalidEx(t) => write!(f, "invalid expire time '{t}'"),
            ParseError::SyntaxError => write!(f, "syntax error"),
        }
    }
}

/// convert a line of user input into a `Command` enum
pub fn parse_command(input: &str) -> Result<Command, ParseError> {
    let split: Vec<&str> = input.split_whitespace().collect();
    if split.is_empty() {
        return Err(ParseError::EmptyCommand);
    }
    let command = split[0].to_ascii_uppercase();
    match command.as_str() {
        "SET" => match split.as_slice() {
            [_cmd, k, v] => Ok(Command::Set {
                key: k.to_string(),
                value: v.to_string(),
                ex: None,
            }),
            [_cmd, k, v, t, sec] => {
                if !t.eq_ignore_ascii_case("EX") {
                    return Err(ParseError::SyntaxError);
                }
                match sec.parse::<u64>() {
                    Ok(number) if number > 0 => Ok(Command::Set {
                        key: k.to_string(),
                        value: v.to_string(),
                        ex: Some(number),
                    }),
                    _ => Err(ParseError::InvalidEx(sec.to_string())),
                }
            }
            _ => Err(ParseError::WrongArgs("SET")),
        },
        "GET" => match split.as_slice() {
            [_cmd, k] => Ok(Command::Get { key: k.to_string() }),
            _ => Err(ParseError::WrongArgs("GET")),
        },
        "DEL" => match split.as_slice() {
            [_cmd, k] => Ok(Command::Del { key: k.to_string() }),
            _ => Err(ParseError::WrongArgs("DEL")),
        },
        _ => Err(ParseError::UnknownCommand(split[0].to_string())),
    }
}


// Unit tests for command parsing and error handling.
#[cfg(test)]
mod tests {
    use super::*;

    // Verifies basic SET parsing, including case-insensitivity and extra whitespace.
    #[test]
    fn test_parse_set_basic() {
        assert_eq!(
            parse_command("SET name CS199"),
            Ok(Command::Set {
                key: "name".to_string(),
                value: "CS199".to_string(),
                ex: None,
            })
        );
        assert_eq!(
            parse_command("  set   key1   val1  \n"),
            Ok(Command::Set {
                key: "key1".to_string(),
                value: "val1".to_string(),
                ex: None,
            })
        );
    }

    // Verifies SET parsing with the optional EX expiration flag in different cases.

    #[test]
    fn test_parse_set_with_ex() {
        assert_eq!(
            parse_command("SET name CS199 EX 60"),
            Ok(Command::Set {
                key: "name".to_string(),
                value: "CS199".to_string(),
                ex: Some(60),
            })
        );
        assert_eq!(
            parse_command("SET name CS199 ex 10"),
            Ok(Command::Set {
                key: "name".to_string(),
                value: "CS199".to_string(),
                ex: Some(10),
            })
        );
    }

    // Verifies basic GET and DEL command parsing.
    #[test]
    fn test_parse_get_and_del() {
        assert_eq!(
            parse_command("GET name"),
            Ok(Command::Get {
                key: "name".to_string()
            })
        );
        assert_eq!(
            parse_command("DEL name"),
            Ok(Command::Del {
                key: "name".to_string()
            })
        );
    }

    // Ensures empty / whitespace-only inputs and unrecognized commands return the expected errors.
    #[test]
    fn test_parse_empty_and_unknown() {
        assert_eq!(parse_command(""), Err(ParseError::EmptyCommand));
        assert_eq!(parse_command("   "), Err(ParseError::EmptyCommand));
        assert_eq!(
            parse_command("PING"),
            Err(ParseError::UnknownCommand("PING".to_string()))
        );
    }

    // Ensures commands with too few or too many argument return WrongArgs.
    #[test]
    fn test_parse_wrong_args() {
        assert_eq!(parse_command("SET"), Err(ParseError::WrongArgs("SET")));
        assert_eq!(parse_command("SET k"), Err(ParseError::WrongArgs("SET")));
        assert_eq!(
            parse_command("SET k v EX"),
            Err(ParseError::WrongArgs("SET"))
        );
        assert_eq!(parse_command("DEL"), Err(ParseError::WrongArgs("DEL")));
        assert_eq!(
            parse_command("DEL k1 k2"),
            Err(ParseError::WrongArgs("DEL"))
        );
        assert_eq!(parse_command("GET"), Err(ParseError::WrongArgs("GET")));
        assert_eq!(
            parse_command("GET k1 k2"),
            Err(ParseError::WrongArgs("GET"))
        );
    }
    
    // Ensures invalid SET options return SyntaxError and non-positive/non-numeric TTLs return InvalidEx.
    #[test]
    fn test_parse_syntax_and_invalid_ex() {
        assert_eq!(parse_command("SET k v PX 60"), Err(ParseError::SyntaxError));
        assert_eq!(
            parse_command("SET k v EX 0"),
            Err(ParseError::InvalidEx("0".to_string()))
        );
        assert_eq!(
            parse_command("SET k v EX -114514"),
            Err(ParseError::InvalidEx("-114514".to_string()))
        );
        assert_eq!(
            parse_command("SET k v EX nowak"),
            Err(ParseError::InvalidEx("nowak".to_string()))
        );
    }
}
