// Integration tests covering TCP server communication, concurrency, persistence, and the CLI client.

use mini_redis::server::run;
use mini_redis::storage::Storage;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

// Spawns an in-memory server on an OS-assigned ephemeral port and returns its bound address.
fn start_memory_server() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let storage = Arc::new(Mutex::new(Storage::new()));

    thread::spawn(move || {
        run(listener, storage);
    });

    addr
}

// Connects to the server and returns separate writer and buffered reader handles for the socket.
fn connect(addr: SocketAddr) -> (TcpStream, BufReader<TcpStream>) {
    let stream = TcpStream::connect(addr).unwrap();
    let writer = stream.try_clone().unwrap();
    let reader = BufReader::new(stream);
    (writer, reader)
}

// Sends a single line-delimited command and returns the trimmed server reply.
fn send_cmd(writer: &mut TcpStream, reader: &mut BufReader<TcpStream>, cmd: &str) -> String {
    writeln!(writer, "{cmd}").unwrap();
    let mut reply = String::new();
    reader.read_line(&mut reply).unwrap();
    reply.trim_end().to_string()
}

// Verifies basic SET, GET, DEL, and unknown-command responses over a single TCP connection.
#[test]
fn test_single_client_basic_commands() {
    let addr = start_memory_server();
    let (mut writer, mut reader) = connect(addr);

    assert_eq!(send_cmd(&mut writer, &mut reader, "GET name"), "(nil)");
    assert_eq!(send_cmd(&mut writer, &mut reader, "SET name rust"), "OK");
    assert_eq!(send_cmd(&mut writer, &mut reader, "GET name"), "rust");
    assert_eq!(send_cmd(&mut writer, &mut reader, "DEL name"), "1");
    assert_eq!(send_cmd(&mut writer, &mut reader, "DEL name"), "0");
    assert_eq!(send_cmd(&mut writer, &mut reader, "GET name"), "(nil)");

    let err = send_cmd(&mut writer, &mut reader, "PING");
    assert!(err.starts_with("(error)"));
}

// Verifies key expiration end-to-end over TCP.
#[test]
fn test_single_client_expiration() {
    let addr = start_memory_server();
    let (mut writer, mut reader) = connect(addr);

    assert_eq!(
        send_cmd(&mut writer, &mut reader, "SET temp val EX 1"),
        "OK"
    );
    assert_eq!(send_cmd(&mut writer, &mut reader, "GET temp"), "val");

    thread::sleep(Duration::from_millis(1100));
    assert_eq!(send_cmd(&mut writer, &mut reader, "GET temp"), "(nil)");
}

// Verifies that mutations made by one client are immediately visible to another client.
#[test]
fn test_multiple_clients_share_data() {
    let addr = start_memory_server();
    let (mut w1, mut r1) = connect(addr);
    let (mut w2, mut r2) = connect(addr);

    assert_eq!(send_cmd(&mut w1, &mut r1, "SET course cs128h"), "OK");
    assert_eq!(send_cmd(&mut w2, &mut r2, "GET course"), "cs128h");

    assert_eq!(send_cmd(&mut w2, &mut r2, "DEL course"), "1");
    assert_eq!(send_cmd(&mut w1, &mut r1, "GET course"), "(nil)");
}

// Stress-tests multiple concurrent TCP clients performing interleaved SET, GET, and DEL operations.
#[test]
fn test_concurrent_clients() {
    let addr = start_memory_server();
    let mut handles = Vec::new();

    for client_id in 0..6 {
        handles.push(thread::spawn(move || {
            let (mut writer, mut reader) = connect(addr);
            for i in 0..20 {
                let key = format!("c{client_id}_k{i}");
                let val = format!("v{i}");
                assert_eq!(
                    send_cmd(&mut writer, &mut reader, &format!("SET {key} {val}")),
                    "OK"
                );
                assert_eq!(
                    send_cmd(&mut writer, &mut reader, &format!("GET {key}")),
                    val
                );
                assert_eq!(
                    send_cmd(&mut writer, &mut reader, &format!("DEL {key}")),
                    "1"
                );
            }
        }));
    }

    for handle in handles {
        handle.join().unwrap();
    }
}

// Verifies that invalid UTF-8 input returns an error and client disconnects do not disrupt other clients.
#[test]
fn test_invalid_utf8_and_disconnect() {
    let addr = start_memory_server();

    {
        let (mut writer, mut reader) = connect(addr);
        writer.write_all(b"\xff\xfe\n").unwrap();

        let mut reply = String::new();
        reader.read_line(&mut reply).unwrap();
        assert_eq!(reply.trim_end(), "(error) invalid UTF-8 in command");
        // Dropping the stream here simulates a client disconnect.

    }

    // Verify that a new client can still connect and issue commands normally.
    let (mut writer, mut reader) = connect(addr);
    assert_eq!(send_cmd(&mut writer, &mut reader, "SET alive yes"), "OK");
    assert_eq!(send_cmd(&mut writer, &mut reader, "GET alive"), "yes");
}

// Verifies that data written to a file-backed server survives a restart using the same backing file.
#[test]
fn test_server_with_file_persistence() {
    let path = std::env::temp_dir()
        .join(format!("mini_redis_server_{}.db", std::process::id()))
        .to_string_lossy()
        .into_owned();
    let _ = fs::remove_file(&path);

    // first run
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let storage = Arc::new(Mutex::new(Storage::open(&path).unwrap()));
        thread::spawn(move || run(listener, storage));

        let (mut writer, mut reader) = connect(addr);
        assert_eq!(send_cmd(&mut writer, &mut reader, "SET saved hello"), "OK");
    }

    // use same file to reload
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let storage = Arc::new(Mutex::new(Storage::open(&path).unwrap()));
        thread::spawn(move || run(listener, storage));

        let (mut writer, mut reader) = connect(addr);
        assert_eq!(send_cmd(&mut writer, &mut reader, "GET saved"), "hello");
    }

    let _ = fs::remove_file(&path);
}

// End-to-end test that spawns the compiled CLI client binary, pipes commands via stdin, and checks stdout.
#[test]
fn test_cli_client_basic() {
    let addr = start_memory_server();

    let mut child = Command::new(env!("CARGO_BIN_EXE_client"))
        .arg(addr.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();

    {
        let mut stdin = child.stdin.take().unwrap();
        writeln!(stdin, "SET cli_k cli_v").unwrap();
        writeln!(stdin, "GET cli_k").unwrap();
        writeln!(stdin, "quit").unwrap();
    }

    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("OK"), "stdout was: {stdout}");
    assert!(stdout.contains("cli_v"), "stdout was: {stdout}");
}
