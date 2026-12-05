# Running mini-redis

1. Clone the repository

   ```sh
   git clone https://github.com/uiuc-cs128h/mini-redis.git
   cd mini-redis
   ```

2. Start the server

   ```sh
   cargo run --bin server
   ```
   or
   ```sh
   cargo run --bin server -- --file data.txt
   ```
   to save data to a file.

3. Start the client

   Open a new terminal in the same folder and run

   ```sh
   cargo run --bin client
   ```
   You can open more terminals and start more clients, and they all share the same data.

4. Try commands

   ```
   SET name cs199
   GET name
   SET temp hello EX 5
   DEL name
   quit
   ```
