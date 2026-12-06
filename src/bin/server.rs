//parses command-line options; opens the storage; starts accepting clients

use mini_redis::server::run;
use mini_redis::storage::Storage;
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

const USAGE: &str = "usage: server [--addr HOST:PORT] [--file PATH]";

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut address = String::from("127.0.0.1:6379");
    let mut file_path: Option<String> = None;

    // each option is a flag followed by its value, so step two at a time
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--addr" && i + 1 < args.len() {
            address = args[i + 1].clone();
            i += 2;
        } else if args[i] == "--file" && i + 1 < args.len() {
            file_path = Some(args[i + 1].clone());
            i += 2;
        } else {
            println!("{USAGE}");
            return;
        }
    }

    // bind first so a busy port is reported before any data is loaded
    let listener = match TcpListener::bind(&address) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("could not listen on {address}: {error}");
            return;
        }
    };
    println!("Listening on {address}");

    match file_path {
        None => {
            println!("Storage: memory only");
            let storage = Storage::new();
            run(listener, Arc::new(Mutex::new(storage)));
        }
        Some(path) => {
            // load any data saved by a previous run
            let storage = match Storage::open(&path) {
                Ok(storage) => storage,
                Err(error) => {
                    eprintln!("could not load {path}: {error}");
                    return;
                }
            };
            println!("Storage: file {path}");
            run(listener, Arc::new(Mutex::new(storage)));
        }
    }
}
