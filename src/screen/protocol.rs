use super::{Alacritty, Column, Dimensions, Line, M, graphics, reports};
use crate::{overview::State, terminal::Terminal};

// Keep ANSI processing in vte. Only retain a fragmented string or a CSI whose
// final byte has not arrived. Ordinary text is handed over in contiguous runs.
#[derive(Default)]
pub(super) struct Scanner {
    escape: Vec<u8>,
    discard: bool,
    st: bool,
}

// Feed redraws to vte in batches. Only include complete numeric CSI commands
// that need no side effects in csi(). Keep private modes and erases of the
// display on the tracked path, even between two ordinary text runs.
fn redraw_prefix(data: &[u8]) -> usize {
    let mut start = 0;
    while let Some(i) = memchr::memchr(27, &data[start..]) {
        start += i;
        let Some(params) = data[start..].strip_prefix(b"\x1b[") else {
            return start;
        };
        let Some(n) = params
            .iter()
            .take(255)
            .position(|b| !matches!(b, b'0'..=b'9' | b';' | b':'))
        else {
            return start;
        };
        if !matches!(params[n], b'm' | b'A'..=b'H' | b'K' | b'd' | b'f') {
            return start;
        }
        start += 3 + n;
    }
    data.len()
}

impl Alacritty {
    pub(super) fn shift(&mut self, delta: i32, history: usize) {
        let alt = self.vt.mode().contains(M::ALT_SCREEN);
        if !alt {
            self.info.prompts.retain_mut(|y| {
                *y -= delta;
                *y >= -(history as i32)
            });
        }
        self.graphics.scroll(alt, delta, history)
    }

    fn ansi(&mut self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        let tracked = !self.info.prompts.is_empty() || self.graphics.active();
        let grid = self.vt.grid();
        let history = grid.history_size();
        let bottom = grid.screen_lines() as i32 - 1;
        let alt = self.vt.mode().contains(M::ALT_SCREEN);
        // Rows rotate in place when history is full. Locate the old bottom
        // row by its cell allocation so wrapped output counts too.
        let anchor = tracked.then(|| std::ptr::from_ref(&grid[Line(bottom)][Column(0)]));
        self.parser.advance(&mut self.vt, self.osc.apply(data));
        let Some(anchor) = anchor else { return };
        if self.vt.mode().contains(M::ALT_SCREEN) != alt {
            if alt {
                self.graphics.clear(true, false)
            }
            return;
        }
        let grid = self.vt.grid();
        let depth = grid.history_size();
        let delta = if depth >= super::HISTORY_LIMIT || alt {
            (0..=bottom + depth as i32)
                .find(|n| std::ptr::eq(anchor, &grid[Line(bottom - n)][Column(0)]))
                .unwrap_or_default()
        } else {
            depth.saturating_sub(history) as i32
        };
        if delta != 0 || history > depth {
            self.shift(delta, depth)
        }
    }

    pub(super) fn parse(&mut self, mut data: &[u8]) {
        let mut scanner = std::mem::take(&mut self.scanner);
        while let Some(&first) = data.first() {
            if scanner.st {
                scanner.st = false;
                if first == b'\\' {
                    data = &data[1..];
                    continue;
                }
                scanner.escape.push(27);
            }
            if scanner.escape.is_empty() {
                let n = if self.info.prompts.is_empty() && !self.graphics.active() {
                    redraw_prefix(data)
                } else {
                    memchr::memchr(27, data).unwrap_or(data.len())
                };
                self.ansi(&data[..n]);
                if n == data.len() {
                    break;
                }
                scanner.escape.push(27);
                data = &data[n + 1..];
                continue;
            }
            let buf = &mut scanner.escape;
            if buf.len() == 1 {
                if first == 27 {
                    data = &data[1..];
                    continue;
                }
                buf.push(first);
                data = &data[1..];
                if !matches!(first, b'[' | b']' | b'_') {
                    if first == b'c' {
                        self.info = Terminal::default();
                        self.graphics.reset();
                        self.reports = Default::default();
                    }
                    self.ansi(buf);
                    buf.clear();
                }
                continue;
            }
            let csi = buf[1] == b'[';
            let n = if csi {
                data.iter()
                    .position(|c| matches!(c, 0x18 | 0x1a | 0x1b | 0x40..=0x7e))
            } else {
                data.iter()
                    .position(|c| matches!(c, 7 | 0x18 | 0x1a | 0x1b))
            };
            let count = n.unwrap_or(data.len());
            if !scanner.discard {
                let limit = if csi {
                    256
                } else if buf[1] == b']' && buf.len() + count > 65536 {
                    graphics::MAX_DATA + 2048
                } else {
                    65536
                };
                if buf.len() + count > limit {
                    scanner.discard = true
                } else {
                    buf.extend_from_slice(&data[..count]);
                    if buf.len() > 65536 && !buf.starts_with(b"\x1b]1337;File=") {
                        scanner.discard = true
                    }
                }
            }
            data = &data[count..];
            let Some((&end, rest)) = data.split_first() else {
                break;
            };
            data = rest;
            if end == 27 {
                scanner.st = true
            }
            if !scanner.discard && !matches!(end, 0x18 | 0x1a) {
                match buf[1] {
                    b'[' if end != 27 => {
                        buf.push(end);
                        self.csi(buf)
                    }
                    b']' => self.osc_command(buf, end),
                    b'_' if end == 27 && buf.get(2) == Some(&b'G') => {
                        let body = &buf[3..];
                        let k = memchr::memchr(b';', body).unwrap_or(body.len());
                        if k <= 1024
                            && let Ok(head) = std::str::from_utf8(&body[..k])
                        {
                            self.graphic(head, body.get(k + 1..).unwrap_or_default())
                        }
                    }
                    _ => {}
                }
            }
            if buf.capacity() > 65536 {
                *buf = Vec::new()
            } else {
                buf.clear()
            }
            scanner.discard = false;
        }
        self.scanner = scanner;
    }

    fn csi(&mut self, data: &[u8]) {
        match &data[2..] {
            b">4;1m" => self.info.modify_keys = 1,
            b">4;2m" => self.info.modify_keys = 2,
            b">4m" | b">4;0m" | b">4n" => self.info.modify_keys = 0,
            b"?4m" => self
                .replies
                .push(format!("\x1b[>4;{}m", self.info.modify_keys).as_bytes()),
            b"?u" => self
                .replies
                .push(format!("\x1b[?{}u", self.keyboard()).as_bytes()),
            b"2J" | b"3J" => {
                let alt = self.vt.mode().contains(M::ALT_SCREEN);
                let history = data[2] == b'3';
                self.graphics.clear(alt, history);
                if !alt {
                    self.info.prompts.retain(|y| (*y >= 0) == history)
                }
                self.ansi(data)
            }
            _ => self.ansi(data),
        }
    }

    pub(super) fn keyboard(&self) -> u8 {
        [
            M::DISAMBIGUATE_ESC_CODES,
            M::REPORT_EVENT_TYPES,
            M::REPORT_ALTERNATE_KEYS,
            M::REPORT_ALL_KEYS_AS_ESC,
            M::REPORT_ASSOCIATED_TEXT,
        ]
        .iter()
        .enumerate()
        .fold(0, |bits, (i, m)| {
            bits | ((self.vt.mode().contains(*m) as u8) << i)
        })
    }

    // ColorRequest callbacks cannot borrow Term during parser.advance.
    // Read overrides between commands, before a later OSC can reset them.
    fn query_colors(&mut self, key: &str, value: &str, end: u8) {
        let term = if end == 7 { "\x07" } else { "\x1b\\" };
        let mut fields = value.split(';');
        let mut code = key.parse::<usize>().unwrap();
        while let Some(field) = fields.next() {
            let (index, prefix, color) = if key == "4" {
                let Some(i) = field.parse::<u8>().ok() else {
                    break;
                };
                let Some(color) = fields.next() else { break };
                (usize::from(i), format!("4;{i}"), color)
            } else {
                if code > 12 {
                    break;
                }
                let index = 256 + code - 10;
                let prefix = code.to_string();
                code += 1;
                (index, prefix, field)
            };
            if color == "?" {
                let c = self.vt.colors()[index].unwrap_or_else(|| super::palette(index));
                self.replies.push(
                    format!(
                        "\x1b]{prefix};rgb:{0:02x}{0:02x}/{1:02x}{1:02x}/{2:02x}{2:02x}{term}",
                        c.r, c.g, c.b
                    )
                    .as_bytes(),
                );
            } else {
                self.ansi(format!("\x1b]{prefix};{color}\x07").as_bytes());
            }
        }
    }

    fn osc_command(&mut self, buf: &[u8], end: u8) {
        let Ok(body) = std::str::from_utf8(&buf[2..]) else {
            return;
        };
        let (key, value) = body.split_once(';').unwrap_or((body, ""));
        match key{
            "4"|"10"|"11"|"12" if value.split(';').any(|p| p == "?") => self.query_colors(key, value, end),
            "7"=>self.info.directory=reports::cwd(value),
            "133"=>{
                if self.vt.mode().contains(M::ALT_SCREEN){return}
                let mut fields=value.split(';');
                match fields.next(){
                    Some("A")=>{
                        self.reports.prompt(&mut self.info);
                        let row=self.vt.grid().cursor.point.line.0;
                        if let Err(index)=self.info.prompts.binary_search(&row){self.info.prompts.insert(index,row)}
                        self.info.phase=Some('A');
                    }
                    Some("B")=>self.info.phase=Some('B'),
                    Some("C")=>{self.info.phase=Some('C');self.info.command_exit=None;}
                    Some("D")=>{self.info.phase=Some('D');self.info.command_exit=fields.next().and_then(|v|v.parse().ok());}
                    _=>{}
                }
            }
            "7501" if value=="?"=>self.replies.push(b"\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\"),
            "7501"=>{self.reports.update(value,&mut self.info);}
            "9" if value.starts_with("4;")=>{
                let mut fields=value[2..].split(';');
                let state=fields.next().and_then(|v|v.parse::<u8>().ok()).unwrap_or_default();
                let progress=fields.next().and_then(|v|v.parse::<u8>().ok()).unwrap_or_default().min(100);
                self.info.progress=(1..=4).contains(&state).then_some((state,progress));
            }
            "9"|"777"=>{
                let text=if key=="777"{
                    let Some(msg)=value.strip_prefix("notify;") else{return};
                    msg.replacen(';'," · ",1)
                }else{value.to_owned()};
                if !text.is_empty() && text.len()<=1024 && reports::clean(&text){
                    self.info.message=Some(text);
                    self.reports.notify(State::Unknown);
                }
            }
            "1337" if value.starts_with("File=")=>{
                let Some((header,data))=value[5..].split_once(':') else{return};
                let mut args="a=T,f=100,q=2".to_owned();
                if !header.split(';').any(|kv|kv=="inline=1"){return}
                for opt in header.split(';'){
                    if let Some((name,n))=opt.split_once('=') && let Ok(n)=n.parse::<u32>(){
                        match name {"width"=>args.push_str(&format!(",c={n}")),"height"=>args.push_str(&format!(",r={n}")),_=>{}}
                    }
                }
                self.graphic(&args,data.as_bytes());
            }
            "8" if value.len()>4096=>self.ansi(b"\x1b]8;;\x07"),
            _=>{self.ansi(buf);self.ansi(b"\x07");}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Engine, Size};
    use super::State;

    #[test]
    fn repainting_with_cursor_moves_matches_fragmented_output() {
        let open = || Engine::Alacritty.open(Size(20, 4)).unwrap().0;
        let (mut batch, mut split) = (open(), open());
        let redraw = "\x1b[2;1H\x1b[32m任务 009\x1b[K\x1b[1A\x1b[1Gtop\x1b[0m";
        assert_eq!(super::redraw_prefix(redraw.as_bytes()), redraw.len());
        for data in [redraw, "\x1b[>4;2m\x1b[3;2fok\x1b[1", "D!\x1b[2J\x1b[Hdone"] {
            batch.advance(data.as_bytes());
            for byte in data.as_bytes() {
                split.advance(&[*byte]);
            }
            assert_eq!(batch.frame(1, None).unwrap(), split.frame(1, None).unwrap());
        }
    }

    #[test]
    fn color_queries_see_overrides_in_order_across_reads() {
        let (mut screen, replies) = Engine::Alacritty.open(Size(20, 4)).unwrap();
        for b in
            b"\x1b]11;#abcdef\x07\x1b]11;?\x1b\\\x1b]111\x07\x1b]11;?\x07\x1b]4;5;#123456;5;?\x07"
        {
            screen.advance(&[*b]);
        }
        assert_eq!(replies.queue.borrow_mut().make_contiguous(), b"\x1b]11;rgb:abab/cdcd/efef\x1b\\\x1b]11;rgb:1010/1515/1e1e\x07\x1b]4;5;rgb:1212/3434/5656\x07");
    }

    #[test]
    fn fragmented_keyboard_queries_and_graphics() {
        let (mut screen, replies) = Engine::Alacritty.open(Size(20, 4)).unwrap();
        for b in b"\x1b[>1u\x1b[?u\x1b[<u\x1b[?u\x1b[>4;2m\x1b[?4m\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b_Ga=T,f=24,i=2,s=1,v=1,C=1,m=1;/w\x1b\\\x1b_Gm=0;AA\x1b\\" {
            screen.advance(&[*b]);
        }
        let frame = screen.frame(1, None).unwrap();
        assert_eq!(frame.terminal.images.len(), 1);
        assert_eq!(frame.pictures.len(), 1);
        assert!(
            replies
                .queue
                .borrow()
                .iter()
                .copied()
                .collect::<Vec<_>>()
                .starts_with(b"\x1b[?1u\x1b[?0u\x1b[>4;2m\x1b_Gi=31;OK\x1b\\")
        );
        screen.advance(b"\x1b_Ga=d,d=I,i=2\x1b\\");
        assert!(screen.frame(2, None).unwrap().terminal.images.is_empty());
    }

    #[test]
    fn program_reports_and_wrapped_links_follow_output() {
        let (mut screen, _) = Engine::Alacritty.open(Size(6, 3)).unwrap();
        screen.advance(b"\x1b]133;A\x07\x1b]8;;https://example.org\x1b\\12345678\x1b]8;;\x07\x1b]7501;id=job:state=working\x07\x1b]7501;id=job/sub:state=blocked:kind=permission\x07");
        let t = screen.frame(1, None).unwrap().terminal;
        assert_eq!(t.links.len(), 2);
        assert_eq!(t.report.unwrap().state, State::Approval);
        screen.advance(b"\x1b]7501;id=job/sub:state=clear\x07\x1b]9;4;1;30\x07\x1b]777;notify;build;ok\x07\r\n\r\n\x1b]133;D;2\x07");
        let t = screen.frame(2, None).unwrap().terminal;
        assert_eq!(t.prompts, vec![-1]);
        assert_eq!(t.command_exit, Some(2));
        assert_eq!(t.progress, Some((1, 30)));
        assert_eq!(t.message.unwrap(), "build · ok");
        assert_eq!(t.report.unwrap().state, State::Working);
        screen.advance(b"\x1b]133;A\x07");
        assert!(screen.frame(3, None).unwrap().terminal.report.is_none());
    }
}
