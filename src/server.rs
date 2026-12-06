//！ tcp server, each client gets its own thread and they all share one storage
use crate::executor::handle_line;
use crate::storage::{Persist, Storage};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

pub fn run<P: Persist + Send + 'static>(listener: TcpListener, storage: Arc<Mutex<Storage<P>>>) {
    for connection in listener.incoming() {
        match connection {
            Ok(stream) => {
                let storage_for_client = Arc::clone(&storage);
                thread::spawn(move || {
                    handle_client(stream, storage_for_client);
                });
            }
            Err(error) => {
                eprintln!("failed to accept a connection: {error}");
            }
        }
    }
}

fn handle_client<P: Persist>(stream: TcpStream, storage: Arc<Mutex<Storage<P>>>) {
    let client_name = get_client_name(&stream);
    println!("{client_name} connected");

    let mut writer = match stream.try_clone() {
        Ok(writer) => writer,
        Err(error) => {
            eprintln!("{client_name} error: {error}");
            return;
        }
    };
    let mut reader = BufReader::new(stream);

    loop {
        let mut line = String::new();
        let reply = match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => run_command(&line, &storage),
            Err(error) => {
                if error.kind() == ErrorKind::InvalidData {
                    String::from("(error) invalid UTF-8 in command")
                } else {
                    eprintln!("{client_name} error: {error}");
                    break;
                }
            }
        };

        if let Err(error) = writeln!(writer, "{reply}") {
            eprintln!("{client_name} error: {error}");
            break;
        }
    }

    println!("{client_name} disconnected");
}

fn run_command<P: Persist>(line: &str, storage: &Mutex<Storage<P>>) -> String {
    match storage.lock() {
        Ok(mut store) => handle_line(line, &mut store),
        Err(_) => String::from("(error) storage is unavailable"),
    }
}

fn get_client_name(stream: &TcpStream) -> String {
    match stream.peer_addr() {
        Ok(address) => address.to_string(),
        Err(_) => String::from("unknown client"),
    }
}
