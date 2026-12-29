use std::io::Write;
fn unhex(s: &str) -> String {
    let b = s.as_bytes();
    let n = |c: u8| if c <= b'9' { c - b'0' } else { c - b'a' + 10 };
    String::from_utf8(b.chunks(2).map(|p| n(p[0]) * 16 + n(p[1])).collect()).unwrap()
}
fn hex(s: &str) -> String { s.bytes().map(|b| format!("{b:02x}")).collect() }
fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a[1] == "art" || a[1] == "time" || a[1] == "model" {
        // one hex-encoded source per line in, one answer per line out
        let all = std::fs::read_to_string(&a[2]).unwrap();
        let out = std::io::stdout();
        let mut out = std::io::BufWriter::new(out.lock());
        std::panic::set_hook(Box::new(|_| {}));
        for line in all.lines() {
            let src = unhex(line);
            let r = std::thread::Builder::new().stack_size(64 << 20).spawn({ let mode = a[1].clone(); move || {
                if mode == "model" {
                    let r = merman::ascii::HeadlessAsciiRenderer::new();
                    return match r.engine.parse_diagram_for_render_model_sync(&src, r.parse) {
                        Ok(Some(m)) => format!("{:?}", m.model()),
                        Ok(None) => "none".into(),
                        Err(e) => format!("err {e:?}"),
                    };
                }
                let r = carrel::diagrams::Renderer::new();
                let t = std::time::Instant::now();
                let got = r.render(&src);
                let ms = t.elapsed().as_secs_f64() * 1000.0;
                let s = match got {
                    Ok(l) => format!("A{}", hex(&l.join("\n"))),
                    Err(Some(_)) => "L".into(),
                    Err(None) => "-".into(),
                };
                if mode == "time" { format!("{:.2} {}", ms, &s[..1]) } else { s }
            }}).unwrap().join().unwrap_or_else(|_| "P".into());
            writeln!(out, "{r}").unwrap();
        }
    }
}
