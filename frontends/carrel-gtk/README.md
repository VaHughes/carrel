# Carrel desktop reader

Install Rust, GTK 4.10 or later and WebKitGTK 6 (2.44 or later), including their development files and pkg-config. From the repository root, open a document with

```sh
cargo run --locked --manifest-path frontends/carrel-gtk/Cargo.toml -- README.md
```

Launch without a filename to choose a file with **Open…**. The desktop preview reads local text files up to 16 MiB. Headings, list markers, emphasis, code and preformatted tables come from the same document model as the terminal reader. Images show their alt text and links show their labels.
