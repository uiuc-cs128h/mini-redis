use std::io::{self, BufRead, BufReader, Write};
use std::net::TcpStream;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut address = String::from("127.0.0.1:6379");
    if args.len() > 1 {
        address = args[1].clone();
    }

    let stream = match TcpStream::connect(&address) {
        Ok(stream) => stream,
        Err(error) => {
            eprintln!("could not connect to {address}: {error}");
            return;
        }
    };
    let mut writer = match stream.try_clone() {
        Ok(writer) => writer,
        Err(error) => {
            eprintln!("connection error: {error}");
            return;
        }
    };
    let mut reader = BufReader::new(stream);

    println!("Connected to {address}. Type 'quit' to exit.");

    loop {
        print!("{address}> ");
        io::stdout().flush().unwrap();

        let mut input = String::new();
        let bytes_read = match io::stdin().read_line(&mut input) {
            Ok(bytes_read) => bytes_read,
            Err(error) => {
                eprintln!("could not read input: {error}");
                break;
            }
        };
        if bytes_read == 0 {
            break;
        }

        let command = input.trim();
        if command.is_empty() {
            continue;
        }
        let lowercase_command = command.to_lowercase();
        if lowercase_command == "quit" || lowercase_command == "exit" {
            break;
        }

        if let Err(error) = writeln!(writer, "{command}") {
            eprintln!("connection lost: {error}");
            break;
        }

        let mut reply = String::new();
        match reader.read_line(&mut reply) {
            Ok(0) => {
                eprintln!("server closed the connection");
                break;
            }
            Ok(_) => println!("{}", reply.trim_end()),
            Err(error) => {
                eprintln!("connection lost: {error}");
                break;
            }
        }
    }
}
