#![allow(dead_code, unused_imports)]
use std::cell::RefCell;
use std::fmt::Write as _;
use std::io::{Read, Write};
use std::rc::Rc;
use ratatui::backend::{Backend, ClearType, CrosstermBackend, WindowSize};
use ratatui::buffer::{Cell, CellDiffOption};
use ratatui::layout::{Position, Rect, Size};
use ratatui::style::{Color, Modifier, Style};
use carrel::render::OscLink;
mod extracted;
mod event {
    pub use crossterm::event::*;
    pub enum InternalEvent { Event(Event), CursorPosition(u16,u16), KeyboardEnhancementFlags(KeyboardEnhancementFlags), PrimaryDeviceAttributes }
    pub mod sys { pub mod unix { #[path = "../../../ct_parse.rs"] pub mod parse; } }
}
mod terminal { pub mod sys { pub fn is_raw_mode_enabled() -> bool { true } } }
use event::*;

fn unhex(s: &str) -> Vec<u8> { (0..s.len()/2).map(|i| u8::from_str_radix(&s[2*i..2*i+2],16).unwrap()).collect() }
fn hex(b: &[u8]) -> String { let mut s=String::new(); for x in b { write!(s,"{x:02x}").unwrap(); } s }

#[derive(Clone)] struct Out(Rc<RefCell<Vec<u8>>>);
impl Write for Out { fn write(&mut self,b:&[u8])->std::io::Result<usize>{self.0.borrow_mut().extend_from_slice(b);Ok(b.len())} fn flush(&mut self)->std::io::Result<()>{Ok(())} }
struct Sized { inner: CrosstermBackend<Out>, size: Rc<RefCell<(u16,u16)>> }
impl Backend for Sized {
    type Error = std::io::Error;
    fn draw<'a,I>(&mut self,c:I)->std::io::Result<()> where I:Iterator<Item=(u16,u16,&'a Cell)>{self.inner.draw(c)}
    fn hide_cursor(&mut self)->std::io::Result<()>{self.inner.hide_cursor()}
    fn show_cursor(&mut self)->std::io::Result<()>{self.inner.show_cursor()}
    fn get_cursor_position(&mut self)->std::io::Result<Position>{Ok(Position::new(0,0))}
    fn set_cursor_position<P:Into<Position>>(&mut self,p:P)->std::io::Result<()>{self.inner.set_cursor_position(p)}
    fn clear(&mut self)->std::io::Result<()>{self.inner.clear()}
    fn clear_region(&mut self,c:ClearType)->std::io::Result<()>{self.inner.clear_region(c)}
    fn append_lines(&mut self,n:u16)->std::io::Result<()>{self.inner.append_lines(n)}
    fn size(&self)->std::io::Result<Size>{let s=self.size.borrow();Ok(Size::new(s.0,s.1))}
    fn window_size(&mut self)->std::io::Result<WindowSize>{unreachable!()}
    fn flush(&mut self)->std::io::Result<()>{Write::flush(&mut self.inner)}
}

fn color(s:&str)->Color{ use Color::*;
    const N:[Color;16]=[Black,Red,Green,Yellow,Blue,Magenta,Cyan,Gray,DarkGray,LightRed,LightGreen,LightYellow,LightBlue,LightMagenta,LightCyan,White];
    match s.as_bytes()[0]{ b'r'=>Reset, b'n'=>N[s[1..].parse::<usize>().unwrap()], b'i'=>Indexed(s[1..].parse().unwrap()),
      _=>{let v=u32::from_str_radix(&s[1..],16).unwrap();Rgb((v>>16) as u8,(v>>8) as u8,v as u8)} } }
fn opt(s:&str)->Option<Color>{ if s=="-"{None}else{Some(color(s))} }
fn style(s:&str)->Style{ let f:Vec<&str>=s.split(',').collect();
    Style{fg:opt(f[0]),bg:opt(f[1]),underline_color:opt(f[2]),add_modifier:Modifier::from_bits_truncate(f[3].parse().unwrap()),sub_modifier:Modifier::from_bits_truncate(f[4].parse().unwrap())} }
fn show_color(c:Option<Color>)->String{ use Color::*; match c { None=>"-".into(), Some(Reset)=>"r".into(), Some(Rgb(r,g,b))=>format!("#{r:02x}{g:02x}{b:02x}"), Some(Indexed(i))=>format!("i{i}"), Some(_)=>"named".into()} }
fn show_style(s:Style)->String{ format!("{},{},{},{},{}",show_color(s.fg),show_color(s.bg),show_color(s.underline_color),s.add_modifier.bits(),s.sub_modifier.bits()) }

/// A script of frames. One line of hex a frame.
fn frames(path:&str){
    let text=std::fs::read_to_string(path).unwrap();
    let out=Out(Rc::new(RefCell::new(vec![]))); let size=Rc::new(RefCell::new((1u16,1u16)));
    let mut term: Option<ratatui::Terminal<Sized>> = None;
    let mut sent:Option<(Vec<OscLink>,(u16,u16))>=None;
    let mut ops:Vec<Vec<&str>>=vec![];
    let mut o=std::io::BufWriter::new(std::io::stdout().lock());
    for line in text.lines(){
        let f:Vec<&str>=line.split(' ').collect();
        match f[0] {
            "N"=>{ *size.borrow_mut()=(f[1].parse().unwrap(),f[2].parse().unwrap()); term=Some(ratatui::Terminal::new(Sized{inner:CrosstermBackend::new(out.clone()),size:size.clone()}).unwrap()); out.0.borrow_mut().clear(); sent=None; writeln!(o,"N").unwrap(); }
            "R"=>{ *size.borrow_mut()=(f[1].parse().unwrap(),f[2].parse().unwrap()); }
            "X"=>{ let s=*size.borrow(); let t=term.as_mut().unwrap(); t.resize(Rect::new(0,0,s.0,s.1)).unwrap(); sent=None; }
            "E"=>{
                let t=term.as_mut().unwrap(); let mut links=vec![];
                let mut w=out.clone();
                crossterm::execute!(w,crossterm::terminal::BeginSynchronizedUpdate,crossterm::event::EnableBracketedPaste).unwrap();
                t.draw(|fr|{ for f in ops.drain(..){ let n=|i:usize|f[i].parse::<u16>().unwrap();
                    let area=fr.area(); let b=fr.buffer_mut();
                    match f[0]{
                        "S"=>{ if n(2)<area.height && n(1)<area.width { b.set_stringn(n(1),n(2),String::from_utf8(unhex(f[5])).unwrap(),f[3].parse().unwrap(),style(f[4])); } }
                        "T"=>{ b.set_style(Rect::new(n(1),n(2),n(3),n(4)),style(f[5])); }
                        "C"=>{ if n(1)+3<=area.width && let Some(c)=b.cell_mut((n(1),n(2))){ c.set_symbol(std::str::from_utf8(&unhex(f[3])).unwrap()); } }
                        "D"=>{ if n(1)+3<=area.width && let Some(c)=b.cell_mut((n(1),n(2))){ c.set_diff_option(match f[3]{"s"=>CellDiffOption::Skip,"a"=>CellDiffOption::AlwaysUpdate,w=>CellDiffOption::ForcedWidth(std::num::NonZeroU16::new(w.parse().unwrap()).unwrap())}); } }
                        "L"=>{ let l=OscLink{x:n(1),y:n(2),w:n(3),text:String::new(),url:String::from_utf8(unhex(f[4])).unwrap(),style:Style::default()}; links.push(l); }
                        _=>unreachable!() } }
                    let mut settled=vec![]; for l in &links { extracted::read_back(fr.buffer_mut(),l,&mut settled); } links=settled;
                    carrel::render::declare_wide_cells(fr);
                }).unwrap();
                let s=*size.borrow();
                let due=!sent.as_ref().is_some_and(|(h,at)|*at==s&&h==&links);
                if due { sent=Some((links.clone(),s)); if !links.is_empty(){ extracted::write_osc8(&mut w,&links).unwrap(); } }
                crossterm::execute!(w,crossterm::terminal::EndSynchronizedUpdate).unwrap();
                writeln!(o,"{}",hex(&std::mem::take(&mut *out.0.borrow_mut()))).unwrap();
            }
            _=>ops.push(f),
        }
    }
}

fn key(c:KeyCode)->String{ use KeyCode as K; match c {
    K::Char(c)=>format!("c{}",c as u32),K::F(n)=>format!("f{n}"),K::Enter=>"enter".into(),K::Esc=>"esc".into(),K::Tab=>"tab".into(),K::BackTab=>"backtab".into(),K::Backspace=>"backspace".into(),K::Insert=>"insert".into(),K::Delete=>"delete".into(),K::Left=>"left".into(),K::Right=>"right".into(),K::Up=>"up".into(),K::Down=>"down".into(),K::Home=>"home".into(),K::End=>"end".into(),K::PageUp=>"pageup".into(),K::PageDown=>"pagedown".into(),
    K::CapsLock=>"o57358".into(),K::ScrollLock=>"o57359".into(),K::NumLock=>"o57360".into(),K::PrintScreen=>"o57361".into(),K::Pause=>"o57362".into(),K::Menu=>"o57363".into(),K::KeypadBegin=>"o57427".into(),K::Null=>"null".into(),
    K::Media(m)=>{ use MediaKeyCode as M; let n=match m {M::Play=>0,M::Pause=>1,M::PlayPause=>2,M::Reverse=>3,M::Stop=>4,M::FastForward=>5,M::Rewind=>6,M::TrackNext=>7,M::TrackPrevious=>8,M::Record=>9,M::LowerVolume=>10,M::RaiseVolume=>11,M::MuteVolume=>12}; format!("o{}",57428+n) }
    K::Modifier(m)=>{ use ModifierKeyCode as M; let n=match m {M::LeftShift=>0,M::LeftControl=>1,M::LeftAlt=>2,M::LeftSuper=>3,M::LeftHyper=>4,M::LeftMeta=>5,M::RightShift=>6,M::RightControl=>7,M::RightAlt=>8,M::RightSuper=>9,M::RightHyper=>10,M::RightMeta=>11,M::IsoLevel3Shift=>12,M::IsoLevel5Shift=>13}; format!("o{}",57441+n) }
}}
fn btn(b:MouseButton)->&'static str{match b{MouseButton::Left=>"l",MouseButton::Middle=>"m",MouseButton::Right=>"r"}}
fn show(e:Event,o:&mut String){ match e {
    Event::Key(k)=>write!(o,"K{}/{}/{} ",key(k.code),k.modifiers.bits(),match k.kind{KeyEventKind::Press=>1,KeyEventKind::Repeat=>2,KeyEventKind::Release=>3}).unwrap(),
    Event::Mouse(m)=>{ use MouseEventKind as M; let k=match m.kind{M::Down(b)=>format!("down{}",btn(b)),M::Up(b)=>format!("up{}",btn(b)),M::Drag(b)=>format!("drag{}",btn(b)),M::Moved=>"moved".into(),M::ScrollDown=>"sd".into(),M::ScrollUp=>"su".into(),M::ScrollLeft=>"sl".into(),M::ScrollRight=>"sr".into()}; write!(o,"M{k}/{}/{}/{} ",m.column,m.row,m.modifiers.bits()).unwrap() }
    Event::Paste(s)=>write!(o,"P{} ",hex(s.as_bytes())).unwrap(),
    _=>{} } }
/// crossterm's `Parser::advance`, word for word.
fn advance(buf:&mut Vec<u8>,bytes:&[u8],more:bool,o:&mut String){
    for (idx,b) in bytes.iter().enumerate(){ let more=idx+1<bytes.len()||more; buf.push(*b);
        match event::sys::unix::parse::parse_event(buf,more){ Ok(Some(ie))=>{ if let InternalEvent::Event(e)=ie{show(e,o)} buf.clear(); } Ok(None)=>{} Err(_)=>buf.clear() } } }
fn events(path:&str){ let text=std::fs::read_to_string(path).unwrap(); let mut o=std::io::BufWriter::new(std::io::stdout().lock());
    for line in text.lines(){ let mut s=String::new(); let mut buf=vec![]; for ch in line.split(','){ let (h,more)=match ch.strip_suffix('+'){Some(h)=>(h,true),None=>(ch,false)}; advance(&mut buf,&unhex(h),more,&mut s); } writeln!(o,"{s}|{}",hex(&buf)).unwrap(); } }
fn scalars(){ let mut o=std::io::BufWriter::new(std::io::stdout().lock());
    for c in (0..=0x10FFFFu32).filter_map(char::from_u32){ let mut s=String::new(); let mut buf=vec![]; let mut t=[0;4]; let b=c.encode_utf8(&mut t).as_bytes(); advance(&mut buf,b,false,&mut s); if s!=format!("Kc{}/0/1 ",c as u32) {writeln!(o,"{:X} {s}|{}",c as u32,hex(&buf)).unwrap();} } }
/// Formulas split on 0x1E.
fn math(path:&str){ use carrel::math_art::{Mode,try_lay_out,lay_out}; let text=std::fs::read_to_string(path).unwrap(); let mut o=std::io::BufWriter::new(std::io::stdout().lock());
    for f in text.split('\u{1e}'){ for mode in [Mode::Display,Mode::Inline]{ let r=std::panic::catch_unwind(||{ let Some(e)=carrel_core::math::parse(f) else {return "-".to_string()}; let a=try_lay_out(&e,mode); let b=lay_out(&e,mode);
        let show=|m:&carrel::math_art::MathBox|format!("{} {} {}",m.width,m.baseline,hex(m.rows.join("\n").as_bytes())); format!("{}|{}",a.as_ref().map_or("none".into(),show),show(&b)) }).unwrap_or("PANIC".into());
        if r.len()>20000 { let mut h=0xcbf29ce484222325u64; for b in r.bytes(){h^=u64::from(b);h=h.wrapping_mul(0x100000001b3);} writeln!(o,"# {} {h:016x}",r.len()).unwrap() } else {writeln!(o,"{r}").unwrap()} } } }
fn styles(tag:&str,o:&mut impl Write){ use carrel::theme as t; use carrel_core::{TokenKind as K,AlertKind as A};
    let mut p=|n:&str,s:Style|writeln!(o,"{tag} {n} {}",show_style(s)).unwrap();
    p("body",t::body()); for b in 0..=255u8{p(&format!("inline{b}"),t::inline(carrel_core::Style(b)));} for l in 0..=7{p(&format!("heading{l}"),t::heading(l));}
    p("marker",t::marker());p("quote_bar",t::quote_bar());p("status",t::status());p("match_normal",t::match_normal());p("match_current",t::match_current());
    for (n,k) in [("Keyword",K::Keyword),("String",K::String),("Comment",K::Comment),("Number",K::Number),("Function",K::Function),("Type",K::Type),("Punctuation",K::Punctuation),("Inserted",K::Inserted),("Deleted",K::Deleted),("Meta",K::Meta),("InsertedWord",K::InsertedWord),("DeletedWord",K::DeletedWord),("Plain",K::Plain)]{p(n,t::token(k));}
    p("annotation",t::annotation());p("annotation_current",t::annotation_current());p("wordmark",t::wordmark());
    for (n,k) in [("Note",A::Note),("Tip",A::Tip),("Important",A::Important),("Warning",A::Warning),("Caution",A::Caution)]{p(n,t::alert(k));}
    p("lamp",t::lamp());p("bar_cut",t::bar_cut(t::lamp()));p("button",t::button());p("button_key",t::button_key());p("dim",t::dim());p("meta_key",t::meta_key());p("meta_value",t::meta_value());p("tag",t::tag());p("selected",t::selected());p("link_selected",t::link_selected());p("dead_link",t::dead_link());p("hover",t::hover());p("selection",t::selection()); }
/// Every style of every palette, then of the palette made from each desktop file.
fn themes(files:&[String]){ use carrel::theme as t; let mut o=std::io::BufWriter::new(std::io::stdout().lock());
    for p in t::PALETTES { for mono in [false,true]{ assert!(t::set_theme(p.name)); t::set_mono(mono); styles(&format!("{} {mono}",t::current_name()),&mut o); } }
    for f in files { let bytes=std::fs::read(f).unwrap(); let name=f.rsplit('/').next().unwrap(); let text=std::str::from_utf8(&bytes).ok(); match text.and_then(carrel::omarchy::parse){ None=>writeln!(o,"{name} none").unwrap(), Some(c)=>{ writeln!(o,"{name} {:06x} {:06x} {:06x} {:06x} {}",c.background,c.foreground,c.accent,c.selection,c.ansi.iter().map(|a|format!("{a:06x}")).collect::<Vec<_>>().join(",")).unwrap();
        let moved=t::install_omarchy(&c); assert!(t::set_theme("OMARCHY")); for mono in [false,true]{t::set_mono(mono); styles(&format!("{name} {moved} {} {mono}",t::current_name()),&mut o);} } } }
    t::set_mono(false); for n in ["dark"," Light ","NORD","nordic","","terminal","Omarchy","carrel-dark"]{ writeln!(o,"set [{n}] {} {}",t::set_theme(n),t::current_name()).unwrap(); } for _ in 0..40{writeln!(o,"cycle {}",t::cycle_theme()).unwrap();} }
fn main(){ let a:Vec<String>=std::env::args().collect(); if a[1]=="math" {std::panic::set_hook(Box::new(|_|{}));}
    let big=std::thread::Builder::new().stack_size(1<<30).spawn(move||match a[1].as_str(){ "frames"=>frames(&a[2]),"events"=>events(&a[2]),"scalars"=>scalars(),"math"=>math(&a[2]),"themes"=>themes(&a[2..]),"b64"=>println!("{}",extracted::b64(&std::fs::read(&a[2]).unwrap())),_=>panic!() }).unwrap(); big.join().unwrap(); }
